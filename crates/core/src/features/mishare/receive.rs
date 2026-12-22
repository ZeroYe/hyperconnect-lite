//! MiShare inbound file transfer over an authenticated SDK channel.
use std::{
    collections::BTreeMap,
    io,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, bail, ensure};
use tokio::{
    fs::{self, File, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom},
    net::TcpStream,
    sync::mpsc,
    task::JoinSet,
    time::{Instant, timeout},
};
use uuid::Uuid;

use super::express::{Control, REPLY_TIMEOUT, Reply, SETUP_TIMEOUT};
use super::{
    FileInfo, MiShare, PC_TRANSFER_SERVICE, TRANSFER_SERVICE, TaskContext, TransferEvent,
    TransferSummary, TransferredFile, safe_name, task_directory,
};
use crate::{
    LinkKind, Result,
    protocol::messages::{
        express::{self, FileChunk},
        mishare::{self, FileSendRequestBody, TAG_COMPLETE, TAG_REQUEST},
    },
    session::Channel,
};
use prost::Message as _;

const LANES: u8 = 8;
const MAX_TCP_BODY: usize = 16 * 1024 * 1024;

impl MiShare {
    pub(super) async fn receive<F>(
        &self,
        resolve_destination: F,
        flat: bool,
        context: &TaskContext,
    ) -> Result<TransferSummary>
    where
        F: Fn() -> PathBuf + Send + Sync,
    {
        context.emit(TransferEvent::WaitingForIncoming);
        let channel = tokio::select! {
            value = self.session.accept_channel(PC_TRANSFER_SERVICE) => value?,
            value = self.session.accept_channel(TRANSFER_SERVICE) => value?,
            _ = context.cancelled() => anyhow::bail!("file receive cancelled"),
        };
        let destination = resolve_destination();
        tracing::info!(
            "[mishare receive] session={} claimed incoming SDK channel: service={} link={} channel={} dest={}",
            self.session.log_id(),
            channel.service(),
            channel.link_kind(),
            channel.id(),
            destination.display(),
        );
        let result = if matches!(channel.link_kind(), LinkKind::Lan | LinkKind::Direct) {
            self.receive_express(channel.clone(), destination, flat, context)
                .await
        } else {
            Err(anyhow::anyhow!(
                "MiShare requires a LAN or Wi-Fi Direct link (current: {})",
                channel.link_kind()
            ))
        };
        let _ = channel.close().await;
        result
    }

    async fn receive_express(
        &self,
        channel: Channel,
        destination: PathBuf,
        flat: bool,
        context: &TaskContext,
    ) -> Result<TransferSummary> {
        let mut control = Control::new(channel.clone());
        let mut allowed_peers = Vec::new();
        for ip in [channel.peer_ip(), self.session.primary_peer_ip()] {
            if !ip.is_unspecified() && !allowed_peers.contains(&ip) {
                allowed_peers.push(ip);
            }
        }
        let mut local_proxies = vec![Ipv4Addr::LOCALHOST];
        for ip in [channel.local_ip(), self.session.local_ip()] {
            if !ip.is_unspecified() && !local_proxies.contains(&ip) {
                local_proxies.push(ip);
            }
        }
        if let Ok(interfaces) = crate::discovery::interfaces() {
            for iface in interfaces {
                if !iface.address.is_unspecified() && !local_proxies.contains(&iface.address) {
                    local_proxies.push(iface.address);
                }
            }
        }
        let mut lanes = ReceiveLanes::start(
            &mut control,
            &channel,
            channel.local_ip(),
            allowed_peers,
            local_proxies,
        )
        .await?;
        let offer = control
            .wait_message(TAG_REQUEST, context)
            .await
            .context("waiting for phone MiExpress file offer")?;
        let request = FileSendRequestBody::decode(offer.body())?;
        let request_id = request.request_id();
        let files: Vec<FileInfo> = request.files.into_iter().map(FileInfo::from).collect();
        tracing::info!(
            "[mishare receive] incoming offer received: request_id={request_id} files={} connected_lanes={}",
            files.len(),
            lanes.connected_count(),
        );
        let result = receive_express_task(
            &mut control,
            &mut lanes,
            &destination,
            flat,
            request_id,
            &files,
            context,
        )
        .await;
        if result.is_err() {
            let cancel = mishare::cancel_request(request_id);
            let _ = timeout(Duration::from_secs(1), control.send_bytes(&cancel)).await;
        }
        result
    }
}

fn split_filename_parts(filename: &str) -> (&str, Option<&str>) {
    let candidate = Path::new(filename);
    let stem = candidate.file_stem().and_then(|s| s.to_str());
    let ext = candidate.extension().and_then(|s| s.to_str());
    match (stem, ext) {
        (Some(s), Some(e)) if !s.is_empty() && !e.is_empty() => (s, Some(e)),
        _ => (filename, None),
    }
}

fn numbered_filename(filename: &str, index: u32) -> String {
    if index == 0 {
        return filename.to_owned();
    }
    let (stem, ext) = split_filename_parts(filename);
    match ext {
        Some(ext) => format!("{stem} ({index}).{ext}"),
        None => format!("{stem} ({index})"),
    }
}

async fn finalize_received_file(
    directory: &Path,
    temporary: &Path,
    filename: &str,
) -> Result<PathBuf> {
    for index in 0..10_000u32 {
        let candidate = directory.join(numbered_filename(filename, index));
        match fs::hard_link(temporary, &candidate).await {
            Ok(()) => {
                let _ = fs::remove_file(temporary).await;
                return Ok(candidate);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
                ) =>
            {
                if fs::try_exists(&candidate).await.unwrap_or(true) {
                    continue;
                }
                fs::rename(temporary, &candidate).await?;
                return Ok(candidate);
            }
            Err(err) => return Err(err.into()),
        }
    }
    bail!("too many duplicate files named `{filename}` in destination directory")
}

async fn receive_express_task(
    control: &mut Control,
    lanes: &mut ReceiveLanes,
    destination: &Path,
    flat: bool,
    request_id: i32,
    offer_files: &[FileInfo],
    context: &TaskContext,
) -> Result<TransferSummary> {
    let count = offer_files.len();
    ensure!(
        count != 0,
        "phone did not send a regular file transfer task"
    );
    let total = offer_files
        .iter()
        .try_fold(0u64, |total, file| total.checked_add(file.size))
        .context("file manifest total size overflow")?;
    let mut remaining: BTreeMap<_, _> = offer_files
        .iter()
        .map(|info| (info.id.as_str(), info))
        .collect();
    ensure!(
        remaining.len() == count,
        "phone file manifest contains duplicate file IDs"
    );
    fs::create_dir_all(destination).await?;
    let directory = if flat {
        destination.to_path_buf()
    } else {
        let dir = task_directory(destination)?;
        fs::create_dir(&dir).await?;
        dir
    };
    context.emit(TransferEvent::Offer(offer_files.to_vec()));
    control
        .send_bytes(&mishare::request_response(request_id))
        .await
        .context("sending MiExpress file offer acceptance")?;
    tracing::info!(
        "[mishare receive] offer accepted: request_id={request_id} dest={} connected_lanes={}",
        directory.display(),
        lanes.connected_count(),
    );
    let mut transferred = 0;
    let mut files = Vec::with_capacity(count);
    let stream_start = Instant::now();
    while !remaining.is_empty() {
        let Reply::StreamSend { id, length, tag } = control
            .next(context, Instant::now() + REPLY_TIMEOUT)
            .await
            .context("waiting for phone MiExpress StreamSend after accepting offer")?
        else {
            bail!("phone did not send expected MiExpress file stream");
        };
        let info = remaining
            .remove(tag.as_str())
            .context("file stream not found in accepted manifest")?;
        ensure!(
            length == -1 || u64::try_from(length).ok() == Some(info.size),
            "file stream size does not match manifest"
        );
        tracing::info!(
            "[mishare receive] stream offer received: id={id} size={} name={} connected_lanes={}",
            info.size,
            info.name,
            lanes.connected_count(),
        );
        let filename = safe_name(&info.name);
        let temporary = directory.join(format!(".{}.partial", Uuid::new_v4()));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await?;
        if info.size > 0 {
            let _ = file.set_len(info.size).await;
        }
        let mut receiver = FileReceiver {
            file,
            id,
            size: info.size,
            written: 0,
            cursor: 0,
            eof: false,
            ranges: BTreeMap::new(),
        };
        let result = async {
            control
                .begin_receive(id)
                .await
                .context("sending MiExpress StreamReceiveBegin")?;
            tracing::info!(
                "[mishare receive] begin_receive sent: id={id} size={} connected_lanes={}",
                info.size,
                lanes.connected_count(),
            );
            let mut last_progress = Instant::now();
            let mut got_first_chunk = false;
            while !receiver.complete() {
                let wait_limit = if lanes.connected_count() == 0 {
                    SETUP_TIMEOUT
                } else {
                    REPLY_TIMEOUT
                };
                let chunk = tokio::select! {
                    chunk = lanes.chunks.recv() => chunk.context("MiExpress TCP receiver ended")??,
                    event = control.next(context, Instant::now() + wait_limit) => {
                        match event {
                            Ok(_) => bail!("unexpected MiExpress control message received during file transfer"),
                            Err(err) => {
                                let connected = lanes.connected_count();
                                if connected == 0 && format!("{err:#}").contains("timed out") {
                                    bail!(
                                        "timed out waiting for phone to connect MiExpress TCP channel (check Windows Firewall / proxy / AP isolation; peers={:?})",
                                        lanes.allowed_peers
                                    );
                                }
                                return Err(err).with_context(|| {
                                    format!(
                                        "timed out waiting for MiExpress TCP file data (stream={id}, written={}/{}, eof={}, lanes={connected})",
                                        receiver.written, receiver.size, receiver.eof
                                    )
                                });
                            }
                        }
                    }
                };
                if !got_first_chunk {
                    got_first_chunk = true;
                    tracing::info!(
                        "[mishare receive] first TCP chunk received: id={id} offset={} len={} connected_lanes={}",
                        chunk.offset,
                        chunk.data.len(),
                        lanes.connected_count(),
                    );
                }
                let written = receiver.write_chunk(chunk).await?;
                transferred += written;
                if last_progress.elapsed() >= Duration::from_millis(80) || receiver.complete() {
                    context.emit(TransferEvent::Progress {
                        filename: info.name.clone(),
                        transferred,
                        total,
                        file_index: files.len() + 1,
                        file_count: count,
                    });
                    last_progress = Instant::now();
                }
            }
            receiver.file.flush().await?;
            drop(receiver);
            let path = finalize_received_file(&directory, &temporary, &filename).await?;
            control
                .end_receive(id)
                .await
                .context("sending MiExpress StreamReceiveEnd")?;
            tracing::info!(
                "[mishare receive] file saved: id={id} bytes={} path={}",
                info.size,
                path.display(),
            );
            Ok::<PathBuf, anyhow::Error>(path)
        }
        .await;
        let path = match result {
            Ok(path) => path,
            Err(error) => {
                let _ = fs::remove_file(&temporary).await;
                return Err(error);
            }
        };
        let file = TransferredFile {
            info: info.clone(),
            path,
        };
        context.emit(TransferEvent::FileComplete(file.clone()));
        files.push(file);
    }
    control
        .wait_message(TAG_COMPLETE, context)
        .await
        .context("waiting for phone MiExpress transfer completion")?;
    control
        .send_bytes(&mishare::complete_response(request_id))
        .await
        .context("sending MiExpress transfer completion acknowledgement")?;
    // Give the sender time to receive FileSendCompleteResponse over KCP and
    // close the channel cleanly before we send LogicalClose.
    control.wait_peer_close(Duration::from_secs(2)).await;
    let ms = stream_start.elapsed().as_millis().max(1);
    let mbps = (transferred as f64 / (1024.0 * 1024.0)) / (ms as f64 / 1000.0);
    tracing::info!(
        "[mishare receive] finished files={} bytes={} elapsed_ms={ms} speed_mbs={mbps:.2} lanes={}",
        files.len(),
        transferred,
        lanes.connected_count(),
    );
    Ok(TransferSummary {
        files,
        bytes: transferred,
    })
}

struct FileReceiver {
    file: File,
    id: i32,
    size: u64,
    written: u64,
    cursor: u64,
    eof: bool,
    ranges: BTreeMap<u64, u64>,
}

impl FileReceiver {
    fn complete(&self) -> bool {
        self.eof && self.written == self.size
    }

    async fn write_chunk(&mut self, chunk: FileChunk) -> Result<u64> {
        ensure!(chunk.id == self.id, "MiExpress file stream ID mismatch");
        let count = chunk.data.len() as u64;
        if count == 0 {
            ensure!(
                chunk.offset == self.size,
                "MiExpress file EOF offset does not match manifest"
            );
            self.eof = true;
            return Ok(0);
        }
        let end = chunk
            .offset
            .checked_add(count)
            .context("MiExpress file offset overflow")?;
        ensure!(
            end <= self.size,
            "MiExpress file chunk exceeds declared size"
        );
        self.record_range(chunk.offset, end)?;
        if chunk.offset != self.cursor {
            self.file.seek(SeekFrom::Start(chunk.offset)).await?;
            self.cursor = chunk.offset;
        }
        self.file.write_all(&chunk.data).await?;
        self.cursor = end;
        self.written += count;
        Ok(count)
    }

    // Parallel TCP lanes can deliver EOF before another lane's final data.
    fn record_range(&mut self, mut start: u64, mut end: u64) -> Result<()> {
        if let Some((&previous, &stop)) = self.ranges.range(..=start).next_back() {
            ensure!(stop <= start, "overlapping MiExpress file chunks");
            if stop == start {
                self.ranges.remove(&previous);
                start = previous;
            }
        }
        if let Some((&next, &stop)) = self.ranges.range(start..).next() {
            ensure!(end <= next, "overlapping MiExpress file chunks");
            if end == next {
                self.ranges.remove(&next);
                end = stop;
            }
        }
        self.ranges.insert(start, end);
        Ok(())
    }
}

struct ReceiveLanes {
    chunks: mpsc::Receiver<Result<FileChunk>>,
    connected: Arc<AtomicUsize>,
    allowed_peers: Vec<Ipv4Addr>,
    _acceptor: JoinSet<()>,
}

impl ReceiveLanes {
    fn connected_count(&self) -> usize {
        self.connected.load(Ordering::Acquire)
    }

    async fn start(
        control: &mut Control,
        channel: &Channel,
        local: Ipv4Addr,
        allowed_peers: Vec<Ipv4Addr>,
        local_proxies: Vec<Ipv4Addr>,
    ) -> Result<Self> {
        ensure!(!channel.is_closed(), "MiExpress control channel closed");
        // Bind wildcard IPv4 with SO_RCVBUF configured before listen() so Windows
        // negotiates proper TCP window scaling cleanly while restricting accepted
        // peers to this session's authenticated IPv4 routes (plus local transparent
        // proxies such as Mihomo/Clash). Every TCP chunk is still AES-128-GCM
        // authenticated with the ephemeral key.
        let listener = crate::transport::net_bypass::bind_tcp_listener_any(1024 * 1024)?;
        let key = rand::random::<[u8; 16]>();
        let port = listener.local_addr()?.port();
        control.send_handshake(port, LANES, &key).await?;
        tracing::info!(
            "[mishare receive] MiExpress TCP handshake sent: local={local}:{port} peers={allowed_peers:?} link={} lanes={LANES}",
            channel.link_kind()
        );

        let (tx, chunks) = mpsc::channel(64);
        let connected = Arc::new(AtomicUsize::new(0));
        let connected_bg = connected.clone();
        let peers_bg = allowed_peers.clone();
        let mut acceptor = JoinSet::new();
        // Some phones open fewer data lanes than advertised or send the Offer
        // concurrently with connecting TCP lanes. Admit 1..=LANES in the background
        // so control messages proceed immediately without blocking on exact lane count.
        acceptor.spawn(async move {
            let mut readers = JoinSet::new();
            let mut deadline = Instant::now() + Duration::from_secs(30);
            while readers.len() < usize::from(LANES) {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let accepted = match timeout(remaining, listener.accept()).await {
                    Ok(Ok(pair)) => pair,
                    Ok(Err(err)) => {
                        tracing::warn!("[mishare receive] MiExpress TCP accept failed: {err:#}");
                        break;
                    }
                    Err(_) => break,
                };
                let (stream, remote) = accepted;
                let direct_peer = peers_bg
                    .iter()
                    .any(|peer| IpAddr::V4(*peer) == remote.ip());
                let local_proxy = local_proxies
                    .iter()
                    .any(|addr| IpAddr::V4(*addr) == remote.ip())
                    || matches!(remote.ip(), IpAddr::V4(v4) if crate::transport::net_bypass::is_fake_ip_proxy(v4));
                if !direct_peer && !local_proxy {
                    tracing::warn!(
                        "[mishare receive] ignoring unexpected MiExpress TCP peer: remote={remote} expected={peers_bg:?}"
                    );
                    continue;
                }
                if readers.is_empty() {
                    if direct_peer {
                        tracing::info!(
                            "[mishare receive] MiExpress TCP first lane accepted: local={:?} remote={remote}",
                            stream.local_addr().ok()
                        );
                    } else {
                        tracing::info!(
                            "[mishare receive] MiExpress TCP first lane accepted via local transparent proxy: local={:?} remote={remote} peers={peers_bg:?}",
                            stream.local_addr().ok()
                        );
                    }
                    // Once the first lane connects, allow up to SETUP_TIMEOUT for remaining lanes.
                    deadline = (Instant::now() + SETUP_TIMEOUT).min(deadline);
                }
                let _ = stream.set_nodelay(true);
                if direct_peer {
                    crate::transport::net_bypass::pin_tcp_stream_to_local(&stream, local);
                }
                let count = connected_bg.fetch_add(1, Ordering::AcqRel) + 1;
                let tx_lane = tx.clone();
                readers.spawn(async move {
                    if let Err(error) = read_lane(stream, &key, &tx_lane).await {
                        let _ = tx_lane.send(Err(error)).await;
                    }
                });
                if count == usize::from(LANES) {
                    tracing::info!("[mishare receive] MiExpress TCP connected: lanes={count}");
                }
            }
            let total_connected = connected_bg.load(Ordering::Acquire);
            if total_connected > 0 && total_connected < usize::from(LANES) {
                tracing::info!(
                    "[mishare receive] MiExpress TCP connected with partial lanes: lanes={total_connected}/{LANES}"
                );
            }
            drop(tx);
            drop(listener);
            while readers.join_next().await.is_some() {}
        });

        Ok(Self {
            chunks,
            connected,
            allowed_peers,
            _acceptor: acceptor,
        })
    }
}

async fn read_lane(
    mut stream: TcpStream,
    key: &[u8; 16],
    tx: &mpsc::Sender<Result<FileChunk>>,
) -> Result<()> {
    let cipher = express::new_cipher(key)?;
    let mut header = [0u8; 10];
    let mut nonce_tag = [0u8; 28];
    while stream.read(&mut header[..1]).await? != 0 {
        stream.read_exact(&mut header[1..]).await?;
        let length = u32::from_be_bytes(header[6..].try_into()?) as usize;
        ensure!(
            (30..=MAX_TCP_BODY).contains(&length),
            "invalid MiExpress TCP packet length"
        );
        stream.read_exact(&mut nonce_tag).await?;
        let nonce: [u8; 12] = nonce_tag[..12].try_into()?;
        let tag: [u8; 16] = nonce_tag[12..28].try_into()?;
        let mut body = vec![0u8; length - 28];
        stream.read_exact(&mut body).await?;
        let chunk = express::decode_tcp_in_place(&cipher, &nonce, &tag, body)?;
        if tx.send(Ok(chunk)).await.is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finalize_received_file_deduplicates_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("hyperclix-flat-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).await.unwrap();

        let write_tmp = |name: &str, body: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            p
        };

        let p0 = finalize_received_file(&dir, &write_tmp(".t0.partial", b"first"), "photo.jpg")
            .await
            .unwrap();
        let p1 = finalize_received_file(&dir, &write_tmp(".t1.partial", b"second"), "photo.jpg")
            .await
            .unwrap();
        let p2 = finalize_received_file(&dir, &write_tmp(".t2.partial", b"third"), "photo.jpg")
            .await
            .unwrap();
        assert_eq!(p0.file_name().unwrap(), "photo.jpg");
        assert_eq!(p1.file_name().unwrap(), "photo (1).jpg");
        assert_eq!(p2.file_name().unwrap(), "photo (2).jpg");
        assert_eq!(std::fs::read(&p0).unwrap(), b"first");
        assert_eq!(std::fs::read(&p1).unwrap(), b"second");
        assert_eq!(std::fs::read(&p2).unwrap(), b"third");

        let r0 = finalize_received_file(&dir, &write_tmp(".r0.partial", b"a"), "README")
            .await
            .unwrap();
        let r1 = finalize_received_file(&dir, &write_tmp(".r1.partial", b"b"), "README")
            .await
            .unwrap();
        assert_eq!(r0.file_name().unwrap(), "README");
        assert_eq!(r1.file_name().unwrap(), "README (1)");

        let d0 = finalize_received_file(&dir, &write_tmp(".d0.partial", b"x"), ".env")
            .await
            .unwrap();
        let d1 = finalize_received_file(&dir, &write_tmp(".d1.partial", b"y"), ".env")
            .await
            .unwrap();
        assert_eq!(d0.file_name().unwrap(), ".env");
        assert_eq!(d1.file_name().unwrap(), ".env (1)");

        let _ = fs::remove_dir_all(&dir).await;
    }
}
