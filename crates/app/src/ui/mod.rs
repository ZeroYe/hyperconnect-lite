//! NekoDrop-inspired GPUI + gpui-kit desktop UI for HyperDrop (macOS & Windows).
//! Architecture:
//! - Custom non-swallowing chrome bar (only the empty drag spacer carries WindowControlArea::Drag)
//! - Collapsible left navigation rail separating Home (Radar/Drop/Recent) from Settings categories
//! - Standalone compact Send Files window (`--send-ui`) with zero Settings clutter
//! - Native async `cx.prompt_for_paths` pickers (zero synchronous `rfd` deadlocks on Windows)
//! - Executor-agnostic lock-free `WakeSignal` bridging daemon IPC to GPUI foreground tasks

mod home;
mod radar;
mod send;
mod settings;
mod theme;
mod wake;

use crate::{
    daemon::{DaemonCommand, DaemonEvent, DaemonHandle, TransferSnapshot, WakeCallback},
    diagnostics::{self, DiagnosticReport},
    single_instance::InstanceGuard,
    tray::{AppTray, TrayAction, TrayState},
    win32_window,
};
use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TaskExt as _,
    TitlebarOptions, Window, WindowBounds, WindowControlArea, WindowOptions, div, point,
    prelude::FluentBuilder as _, px, size,
    component::{
        StyledExt as _, h_flex,
        input::{InputEvent, InputState},
        scroll::ScrollableElement as _,
        v_flex,
    },
};
use hyperdrop_core::{
    AccountRecord, AppConfig, TransferRecord, config::ThemePreference, discovery::DeviceEndpoint,
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use theme::{AppAssets, AppIcon, Palette};
use wake::WakeSignal;

pub const MAIN_WINDOW_TITLE: &str = "HyperDrop";
pub const SEND_WINDOW_TITLE: &str = "用 HyperDrop 发送";

const MAIN_COMPACT_W: f32 = 500.0;
const MAIN_COMPACT_H: f32 = 690.0;
const MAIN_EXPANDED_W: f32 = 780.0;
const MAIN_EXPANDED_H: f32 = 670.0;
const SEND_W: f32 = 432.0;
const SEND_H_CONTEXT: f32 = 515.0;
const SEND_H_INAPP: f32 = 585.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavPage {
    Home,
    General,
    Transfer,
    Account,
    History,
    Diagnostics,
    About,
}

impl NavPage {
    pub fn slug(self) -> &'static str {
        match self {
            NavPage::Home => "home",
            NavPage::General => "settings",
            NavPage::Transfer => "transfer",
            NavPage::Account => "account",
            NavPage::History => "history",
            NavPage::Diagnostics => "diagnostics",
            NavPage::About => "about",
        }
    }

    pub fn from_slug(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "settings" | "general" => NavPage::General,
            "transfer" | "clipboard" => NavPage::Transfer,
            "account" | "login" => NavPage::Account,
            "history" => NavPage::History,
            "diagnostics" | "logs" => NavPage::Diagnostics,
            "about" => NavPage::About,
            _ => NavPage::Home,
        }
    }

    pub fn is_settings_section(self) -> bool {
        self != NavPage::Home
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendUiMode {
    ContextMenu,
    InApp,
}

#[derive(Clone, Debug)]
pub enum WindowKind {
    Main(NavPage),
    Send {
        files: Vec<PathBuf>,
        mode: SendUiMode,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecentTab {
    Received,
    Sent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryFilter {
    All,
    Received,
    Sent,
}

pub struct HyperDropApp {
    pub(crate) is_send_window: bool,
    pub(crate) page: NavPage,
    pub(crate) sidebar_expanded: bool,
    pub(crate) config: AppConfig,
    pub(crate) account: Option<AccountRecord>,
    pub(crate) avatar_image: Option<Arc<Image>>,
    pub(crate) avatar_loaded_path: Option<PathBuf>,
    pub(crate) qr_image: Option<Arc<Image>>,
    pub(crate) show_qr_panel: bool,
    pub(crate) qr_status: String,
    pub(crate) session_status: String,
    pub(crate) devices: Vec<DeviceEndpoint>,
    pub(crate) connected_peers: Vec<(std::net::Ipv4Addr, u16)>,
    pub(crate) history: Vec<TransferRecord>,
    pub(crate) recent_tab: RecentTab,
    pub(crate) history_filter: HistoryFilter,
    pub(crate) send_queue: Vec<PathBuf>,
    pub(crate) send_mode: SendUiMode,
    pub(crate) send_awaiting_result: bool,
    pub(crate) send_result_overlay: Option<(bool, String)>,
    pub(crate) inline_notice: Option<String>,
    pub(crate) transfer: Option<TransferSnapshot>,
    pub(crate) logs: VecDeque<String>,
    pub(crate) daemon: Option<DaemonHandle>,
    pub(crate) tray: Option<AppTray>,
    pub(crate) preview_mode: bool,
    pub(crate) diag_report: Option<DiagnosticReport>,
    pub(crate) diag_copied: bool,
    pub(crate) device_name_input: Entity<InputState>,
    pub(crate) path_input: Entity<InputState>,
    pub(crate) dir_presets: Vec<(&'static str, PathBuf)>,
    pub(crate) dir_exists: bool,
    _window_visible: Arc<AtomicBool>,
    pub(crate) last_outer_pos: Option<[f32; 2]>,
    _subscriptions: Vec<Subscription>,
    _bg_tasks: Vec<Task<()>>,
}

impl HyperDropApp {
    pub fn new(
        config: AppConfig,
        kind: WindowKind,
        preview_step: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        theme::apply_theme(
            config.theme_mode,
            config.accent_color,
            config.card_radius,
            Some(window),
            cx,
        );

        let preview_mode = preview_step.is_some();
        let (is_send_window, initial_page, initial_files, send_mode) = match kind {
            WindowKind::Main(p) => (false, p, Vec::new(), SendUiMode::InApp),
            WindowKind::Send { files, mode } => (true, NavPage::Home, files, mode),
        };
        let sidebar_expanded = !is_send_window && initial_page.is_settings_section();

        let initial_dev_name = config.device_name.clone();
        let device_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入电脑显示名称")
                .default_value(initial_dev_name)
        });

        let initial_path = config.receive_dir.display().to_string();
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("选择或输入接收文件夹路径")
                .default_value(initial_path)
        });

        let mut subscriptions = vec![
            cx.subscribe_in(&device_name_input, window, {
                let input = device_name_input.clone();
                move |this, _, ev: &InputEvent, _window, cx| match ev {
                    InputEvent::Change => {
                        let val = input.read(cx).value().trim().to_string();
                        if !val.is_empty() {
                            this.config.device_name = val;
                        }
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.save_config();
                        cx.notify();
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(&path_input, window, {
                let input = path_input.clone();
                move |this, _, ev: &InputEvent, _window, cx| match ev {
                    InputEvent::Change => {
                        let val = input.read(cx).value().to_string();
                        this.config.receive_dir = PathBuf::from(&val);
                        this.dir_exists = this.config.receive_dir.exists();
                        cx.notify();
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.save_config();
                        cx.notify();
                    }
                    _ => {}
                }
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.config.theme_mode == ThemePreference::System {
                    theme::apply_theme(
                        this.config.theme_mode,
                        this.config.accent_color,
                        this.config.card_radius,
                        Some(window),
                        cx,
                    );
                    cx.notify();
                }
            }),
        ];

        let _ = &mut subscriptions;

        let (account, qr_status, session_status, devices, connected_peers, history, qr_image) =
            if preview_mode {
                build_preview_fixture()
            } else {
                (
                    None,
                    "点击下方按钮生成二维码，使用小米手机/平板扫码登录".into(),
                    "正在连接后台服务…".into(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    None,
                )
            };

        let wake_signal = WakeSignal::new();
        let wake_cb: WakeCallback = {
            let sig = wake_signal.clone();
            Arc::new(move || sig.notify())
        };

        let window_visible = Arc::new(AtomicBool::new(true));
        let (daemon, tray) = if preview_mode {
            (None, None)
        } else {
            match crate::ipc::ensure_daemon_and_connect(wake_cb.clone(), is_send_window) {
                Ok(h) => {
                    let _ = h.tx.try_send(DaemonCommand::StartService);
                    (Some(h), None)
                }
                Err(e) => {
                    tracing::warn!(
                        "daemon IPC unavailable ({e:#}); falling back to embedded runtime"
                    );
                    let h = crate::daemon::spawn_daemon_with_sink(
                        config.clone(),
                        |_| {},
                        Some((wake_cb.clone(), window_visible.clone())),
                    );
                    let _ = h.tx.try_send(DaemonCommand::StartService);
                    let embedded_tray = if !is_send_window {
                        AppTray::new(
                            wake_cb.clone(),
                            TrayState {
                                show_tray: config.show_tray_icon,
                                clipboard_enabled: config.clipboard_sync_enabled,
                                auto_open_folder: config.auto_open_folder_on_receive,
                            },
                        )
                        .ok()
                    } else {
                        None
                    };
                    (Some(h), embedded_tray)
                }
            }
        };

        // Wake the event pump once immediately so initial IPC snapshot drains on frame 1.
        wake_signal.notify();

        let event_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                wake_signal.notified().await;
                let alive = this.update_in(cx, |app, window, cx| {
                    app.drain_events(window, cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        let dir_exists = config.receive_dir.exists();
        let dir_presets = build_dir_presets();

        let mut app = Self {
            is_send_window,
            page: initial_page,
            sidebar_expanded,
            config,
            account,
            avatar_image: None,
            avatar_loaded_path: None,
            qr_image,
            show_qr_panel: false,
            qr_status,
            session_status,
            devices,
            connected_peers,
            history,
            recent_tab: RecentTab::Received,
            history_filter: HistoryFilter::All,
            send_queue: initial_files,
            send_mode,
            send_awaiting_result: false,
            send_result_overlay: None,
            inline_notice: None,
            transfer: None,
            logs: VecDeque::new(),
            daemon,
            tray,
            preview_mode,
            diag_report: None,
            diag_copied: false,
            device_name_input,
            path_input,
            dir_presets,
            dir_exists,
            _window_visible: window_visible,
            last_outer_pos: None,
            _subscriptions: subscriptions,
            _bg_tasks: vec![event_task],
        };

        if initial_page == NavPage::Diagnostics {
            app.diag_report = Some(if preview_mode {
                diagnostics::demo_report()
            } else {
                diagnostics::run_diagnostics(&app.config)
            });
        }
        if initial_page == NavPage::Account && !preview_mode && app.account.is_none() {
            app.start_qr_login(cx);
        }

        app
    }

    pub(crate) fn palette(&self, window: &Window) -> Palette {
        let is_dark = theme::resolve_is_dark(self.config.theme_mode, Some(window.appearance()));
        Palette::build(is_dark, self.config.accent_color, self.config.card_radius)
    }

    fn drain_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut drained = Vec::new();
        if let Some(d) = &self.daemon {
            while let Ok(ev) = d.rx.try_recv() {
                drained.push(ev);
            }
        }
        let mut changed = !drained.is_empty();
        for ev in drained {
            self.apply_daemon_event(ev, window, cx);
        }

        let mut tray_actions = Vec::new();
        if let Some(t) = &self.tray {
            while let Some(act) = t.poll_action() {
                tray_actions.push(act);
            }
        }
        for act in tray_actions {
            changed = true;
            match act {
                TrayAction::OpenHome => {
                    self.navigate_to(NavPage::Home, window, cx);
                    window.activate_window();
                }
                TrayAction::OpenSend => crate::ipc::spawn_send_window(&[]),
                TrayAction::OpenSettings => {
                    self.navigate_to(NavPage::General, window, cx);
                    window.activate_window();
                }
                TrayAction::OpenDiagnostics => {
                    self.navigate_to(NavPage::Diagnostics, window, cx);
                    window.activate_window();
                }
                TrayAction::ToggleClipboard => {
                    self.config.clipboard_sync_enabled = !self.config.clipboard_sync_enabled;
                    self.save_config();
                }
                TrayAction::ToggleAutoOpenFolder => {
                    self.config.auto_open_folder_on_receive =
                        !self.config.auto_open_folder_on_receive;
                    self.save_config();
                }
                TrayAction::Quit => {
                    self.send_cmd(DaemonCommand::Shutdown);
                    window.remove_window();
                    cx.quit();
                }
            }
        }

        if changed {
            cx.notify();
        }
    }

    fn apply_daemon_event(
        &mut self,
        ev: DaemonEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            DaemonEvent::AccountUpdated(acc) => {
                if acc.is_some() {
                    self.show_qr_panel = false;
                }
                self.account = acc;
                self.sync_avatar_image();
            }
            DaemonEvent::QrReady { png_bytes } => {
                self.qr_image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png_bytes)));
            }
            DaemonEvent::QrStatus(s) => self.qr_status = s,
            DaemonEvent::DevicesUpdated(d) => self.devices = d,
            DaemonEvent::ConnectedPeersUpdated(peers) => self.connected_peers = peers,
            DaemonEvent::HistoryUpdated(records) => self.history = records,
            DaemonEvent::ConfigUpdated(cfg) => {
                let appearance_changed = self.config.theme_mode != cfg.theme_mode
                    || self.config.accent_color != cfg.accent_color
                    || self.config.card_radius != cfg.card_radius;
                let dir_changed = self.config.receive_dir != cfg.receive_dir;
                let name_changed = self.config.device_name != cfg.device_name;
                self.config = cfg;
                self.dir_exists = self.config.receive_dir.exists();
                if appearance_changed {
                    theme::apply_theme(
                        self.config.theme_mode,
                        self.config.accent_color,
                        self.config.card_radius,
                        Some(window),
                        cx,
                    );
                }
                if dir_changed {
                    let text = self.config.receive_dir.display().to_string();
                    self.path_input.update(cx, |s, cx| {
                        s.set_value(text, window, cx);
                    });
                }
                if name_changed {
                    let name = self.config.device_name.clone();
                    self.device_name_input.update(cx, |s, cx| {
                        s.set_value(name, window, cx);
                    });
                }
                if let Some(t) = &self.tray {
                    t.apply_state(TrayState {
                        show_tray: self.config.show_tray_icon,
                        clipboard_enabled: self.config.clipboard_sync_enabled,
                        auto_open_folder: self.config.auto_open_folder_on_receive,
                    });
                }
            }
            DaemonEvent::NavigateTo(slug) => {
                if !self.is_send_window {
                    let target = NavPage::from_slug(&slug);
                    self.navigate_to(target, window, cx);
                    window.activate_window();
                }
            }
            DaemonEvent::AppendSendFiles(files) => {
                if self.is_send_window {
                    for p in files {
                        if !self.send_queue.contains(&p) {
                            self.send_queue.push(p);
                        }
                    }
                    window.activate_window();
                }
            }
            DaemonEvent::SessionState(s) => self.session_status = s,
            DaemonEvent::TransferUpdated(tr) => {
                if let Some(ref snap) = tr
                    && snap.done
                {
                    if self.send_awaiting_result {
                        self.send_awaiting_result = false;
                        if snap.failed {
                            self.send_result_overlay = Some((false, format!("发送失败：{}", snap.status)));
                        } else {
                            self.send_queue.clear();
                            self.send_result_overlay = Some((true, format!("{} · 传输完成", snap.direction)));
                        }
                    }
                    // Auto-clear completed transfer banner after 4s on Home.
                    let clear_task = cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(4)).await;
                        let _ = this.update(cx, |app, cx| {
                            if app.transfer.as_ref().is_some_and(|t| t.done) {
                                app.transfer = None;
                                cx.notify();
                            }
                        });
                    });
                    clear_task.detach();
                }
                self.transfer = tr;
            }
            DaemonEvent::ClipboardToast { .. } => {}
            DaemonEvent::Log(l) => {
                self.logs.push_back(l);
                while self.logs.len() > 250 {
                    self.logs.pop_front();
                }
            }
        }
    }

    fn sync_avatar_image(&mut self) {
        let desired = self.account.as_ref().and_then(|a| a.avatar_path.clone());
        if desired == self.avatar_loaded_path {
            return;
        }
        self.avatar_loaded_path = desired.clone();
        self.avatar_image = desired.and_then(|p| {
            let bytes = std::fs::read(&p).ok()?;
            let fmt = match p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("png") => ImageFormat::Png,
                Some("webp") => ImageFormat::Webp,
                Some("gif") => ImageFormat::Gif,
                _ => ImageFormat::Jpeg,
            };
            Some(Arc::new(Image::from_bytes(fmt, bytes)))
        });
    }

    pub(crate) fn send_cmd(&self, cmd: DaemonCommand) {
        if let Some(d) = &self.daemon {
            let _ = d.tx.try_send(cmd);
        }
    }

    pub(crate) fn save_config(&mut self) {
        self.dir_exists = self.config.receive_dir.exists();
        if let Some(t) = &self.tray {
            t.apply_state(TrayState {
                show_tray: self.config.show_tray_icon,
                clipboard_enabled: self.config.clipboard_sync_enabled,
                auto_open_folder: self.config.auto_open_folder_on_receive,
            });
        }
        if !self.preview_mode {
            if self.daemon.is_some() {
                self.send_cmd(DaemonCommand::UpdateConfig(self.config.clone()));
            } else {
                let _ = self.config.save();
            }
        }
    }

    pub(crate) fn navigate_to(
        &mut self,
        target: NavPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page = target;
        let should_expand = target.is_settings_section();
        if self.sidebar_expanded != should_expand {
            self.sidebar_expanded = should_expand;
            self.resize_main_window(window);
        }
        if target == NavPage::Diagnostics {
            self.run_diagnostics(cx);
        }
        if target == NavPage::Account && !self.preview_mode && self.account.is_none() && self.qr_image.is_none() {
            self.start_qr_login(cx);
        }
        cx.notify();
    }

    fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_expanded = !self.sidebar_expanded;
        self.resize_main_window(window);
        cx.notify();
    }

    fn resize_main_window(&self, window: &mut Window) {
        if self.is_send_window {
            return;
        }
        let (w, h) = if self.sidebar_expanded {
            (MAIN_EXPANDED_W, MAIN_EXPANDED_H)
        } else {
            (MAIN_COMPACT_W, MAIN_COMPACT_H)
        };
        window.resize(size(px(w), px(h)));
    }

    pub(crate) fn set_theme_mode(
        &mut self,
        mode: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.theme_mode = mode;
        theme::apply_theme(
            self.config.theme_mode,
            self.config.accent_color,
            self.config.card_radius,
            Some(window),
            cx,
        );
        self.save_config();
        cx.notify();
    }

    fn cycle_theme_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.config.theme_mode {
            ThemePreference::System => ThemePreference::Light,
            ThemePreference::Light => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::System,
        };
        self.set_theme_mode(next, window, cx);
    }

    pub(crate) fn set_receive_dir(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.receive_dir = dir.clone();
        self.dir_exists = dir.exists();
        let text = dir.display().to_string();
        self.path_input.update(cx, |state, cx| {
            state.set_value(text, window, cx);
        });
        self.save_config();
        cx.notify();
    }

    pub(crate) fn pick_receive_dir_async(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择文件接收目录".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |app, window, cx| {
                    app.set_receive_dir(dir, window, cx);
                });
            }
        })
        .detach();
    }

    pub(crate) fn pick_files_async(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        send_target: Option<DeviceEndpoint>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择要发送的文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update_in(cx, |app, window, cx| {
                    if let Some(dev) = send_target {
                        app.send_dropped_files_to_device(dev, &paths, window, cx);
                    } else {
                        app.add_paths_to_queue(&paths, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn pick_folders_async(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        send_target: Option<DeviceEndpoint>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("选择要发送的文件夹".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update_in(cx, |app, window, cx| {
                    if let Some(dev) = send_target {
                        app.send_dropped_files_to_device(dev, &paths, window, cx);
                    } else {
                        app.add_paths_to_queue(&paths, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn add_paths_to_queue(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut added = 0usize;
        for p in paths {
            if !self.send_queue.contains(p) {
                self.send_queue.push(p.clone());
                added += 1;
            }
        }
        if added > 0 {
            self.inline_notice = None;
            self.send_result_overlay = None;
            cx.notify();
        }
    }

    pub(crate) fn paste_from_clipboard_into_queue(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            self.inline_notice = Some("剪贴板为空，可先复制文件路径或文本后再粘贴。".into());
            cx.notify();
            return;
        };
        let Some(text) = item.text() else {
            self.inline_notice = Some("暂不支持粘贴该剪贴板格式，请直接拖放文件或点击「添加文件」。".into());
            cx.notify();
            return;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.inline_notice = Some("剪贴板文本为空。".into());
            cx.notify();
            return;
        }
        let mut existing_paths = Vec::new();
        for line in trimmed.lines() {
            let candidate = line
                .trim()
                .trim_matches('"')
                .strip_prefix("file://")
                .unwrap_or_else(|| line.trim().trim_matches('"'));
            let p = PathBuf::from(candidate);
            if p.exists() {
                existing_paths.push(p);
            }
        }
        if !existing_paths.is_empty() {
            self.add_paths_to_queue(&existing_paths, cx);
            return;
        }
        // Save clipboard text as a temporary UTF-8 note file so it can be sent cleanly via MiShare.
        let note_path = std::env::temp_dir().join("HyperDrop剪贴板文本.txt");
        if std::fs::write(&note_path, trimmed.as_bytes()).is_ok() {
            if !self.send_queue.contains(&note_path) {
                self.send_queue.push(note_path);
            }
            self.inline_notice = Some("已将剪贴板文本打包为「HyperDrop剪贴板文本.txt」，点击上方设备即可发送。".into());
        } else {
            self.inline_notice = Some("无法创建剪贴板临时文本文件。".into());
        }
        cx.notify();
    }

    pub(crate) fn trigger_device_send(
        &mut self,
        dev: DeviceEndpoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.account.is_none() {
            if self.is_send_window {
                crate::ipc::spawn_main_window("account");
            } else {
                self.navigate_to(NavPage::Account, window, cx);
                self.start_qr_login(cx);
            }
            return;
        }
        if self.send_queue.is_empty() {
            self.pick_files_async(window, cx, Some(dev));
            return;
        }
        let files = self.send_queue.clone();
        self.dispatch_send(dev, files, cx);
    }

    pub(crate) fn send_dropped_files_to_device(
        &mut self,
        dev: DeviceEndpoint,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        if self.account.is_none() {
            self.add_paths_to_queue(paths, cx);
            if !self.is_send_window {
                self.navigate_to(NavPage::Account, window, cx);
                self.start_qr_login(cx);
            }
            return;
        }
        self.dispatch_send(dev, paths.to_vec(), cx);
    }

    fn dispatch_send(
        &mut self,
        dev: DeviceEndpoint,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        self.send_awaiting_result = true;
        self.send_result_overlay = None;
        self.inline_notice = None;
        if self.preview_mode {
            let name = files[0]
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "文件".into());
            self.transfer = Some(TransferSnapshot {
                direction: format!("发送 → {}", dev.name),
                filename: name,
                transferred: 68,
                total: 100,
                status: "预览模式演示中".into(),
                done: false,
                failed: false,
                show_popup: true,
                peer_key: Some((dev.ip, dev.port)),
            });
        } else {
            self.send_cmd(DaemonCommand::SendFiles(dev, files));
        }
        cx.notify();
    }

    pub(crate) fn refresh_devices(&mut self) {
        self.send_cmd(DaemonCommand::RefreshDevices);
    }

    pub(crate) fn connect_device(&mut self, dev: DeviceEndpoint) {
        self.send_cmd(DaemonCommand::ConnectDevice(dev));
    }

    pub(crate) fn start_qr_login(&mut self, cx: &mut Context<Self>) {
        self.show_qr_panel = true;
        if !self.preview_mode {
            self.qr_image = None;
            self.qr_status = "正在申请小米账号登录二维码…".into();
            self.send_cmd(DaemonCommand::StartQrLogin);
        }
        cx.notify();
    }

    pub(crate) fn cancel_qr_login(&mut self, cx: &mut Context<Self>) {
        self.show_qr_panel = false;
        self.send_cmd(DaemonCommand::CancelQrLogin);
        cx.notify();
    }

    pub(crate) fn logout(&mut self, cx: &mut Context<Self>) {
        self.show_qr_panel = false;
        self.qr_image = None;
        self.account = None;
        self.connected_peers.clear();
        self.send_cmd(DaemonCommand::Logout);
        cx.notify();
    }

    pub(crate) fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.history.clear();
        self.send_cmd(DaemonCommand::ClearHistory);
        cx.notify();
    }

    pub(crate) fn run_diagnostics(&mut self, cx: &mut Context<Self>) {
        self.diag_report = Some(if self.preview_mode {
            diagnostics::demo_report()
        } else {
            diagnostics::run_diagnostics(&self.config)
        });
        self.diag_copied = false;
        cx.notify();
    }

    fn persist_window_pos(&mut self, window: &Window) {
        if self.preview_mode {
            return;
        }
        let origin = window.bounds().origin;
        let pos = [f32::from(origin.x), f32::from(origin.y)];
        if !pos[0].is_finite() || !pos[1].is_finite() {
            return;
        }
        if self.last_outer_pos == Some(pos) {
            return;
        }
        self.last_outer_pos = Some(pos);
        if self.daemon.is_some() {
            self.send_cmd(DaemonCommand::UpdateWindowPos {
                is_send: self.is_send_window,
                pos,
            });
        } else {
            let _ = AppConfig::save_window_pos(self.is_send_window, pos);
        }
    }

    fn render_chrome_bar(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_icon = match self.config.theme_mode {
            ThemePreference::System => AppIcon::Monitor,
            ThemePreference::Light => AppIcon::Sun,
            ThemePreference::Dark => AppIcon::Moon,
        };

        let (dot_color, status_text, status_bg, status_fg) = if self.account.is_none() {
            (pal.amber, "未登录".to_string(), pal.amber_soft, pal.amber)
        } else if !self.connected_peers.is_empty() {
            (
                pal.green,
                format!("已就绪 · {}", self.connected_peers.len()),
                pal.green_soft,
                pal.green_text,
            )
        } else {
            (pal.accent, "搜索中".to_string(), pal.accent_soft, pal.accent)
        };

        #[allow(unused_mut)]
        let mut bar = h_flex()
            .w_full()
            .h(px(42.0))
            .bg(pal.canvas_bg)
            .border_b_1()
            .border_color(pal.divider)
            .items_center()
            .pl(px(if cfg!(target_os = "macos") { 0.0 } else { 10.0 }))
            .pr(px(if cfg!(target_os = "macos") { 10.0 } else { 0.0 }));

        // Leave clean space for macOS traffic lights while keeping it draggable.
        #[cfg(target_os = "macos")]
        {
            bar = bar.child(
                div()
                    .w(px(74.0))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            );
        }

        // Left interactive cluster (explicitly outside WindowControlArea::Drag).
        let mut left = h_flex().items_center().gap(px(8.0));
        if !self.is_send_window {
            left = left.child(
                div()
                    .id("chrome-sidebar-toggle")
                    .h(px(28.0))
                    .w(px(28.0))
                    .rounded(px(7.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.card_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_sidebar(window, cx);
                    }))
                    .child(
                        theme::icon(AppIcon::Menu)
                            .size(px(15.0))
                            .text_color(pal.text_secondary),
                    ),
            );
        }

        left = left
            .child(
                div()
                    .h(px(22.0))
                    .w(px(22.0))
                    .rounded(px(6.0))
                    .bg(pal.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        theme::icon(AppIcon::Zap)
                            .size(px(13.0))
                            .text_color(pal.accent_fg),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .font_bold()
                    .text_color(pal.text_primary)
                    .child(if self.is_send_window {
                        SEND_WINDOW_TITLE
                    } else {
                        MAIN_WINDOW_TITLE
                    }),
            );

        if !self.is_send_window {
            left = left.child(
                div()
                    .id("chrome-status-pill")
                    .px(px(8.0))
                    .py(px(2.5))
                    .rounded_full()
                    .bg(status_bg)
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.account.is_none() {
                            this.navigate_to(NavPage::Account, window, cx);
                            this.start_qr_login(cx);
                        } else {
                            this.navigate_to(NavPage::Home, window, cx);
                        }
                    }))
                    .child(div().h(px(6.0)).w(px(6.0)).rounded_full().bg(dot_color))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_semibold()
                            .text_color(status_fg)
                            .child(status_text),
                    ),
            );
        }

        // Middle drag spacer — the ONLY element with WindowControlArea::Drag on Windows/Linux!
        let drag_spacer = div()
            .flex_1()
            .h_full()
            .window_control_area(WindowControlArea::Drag);

        // Right controls: Theme cycle button + Windows/Linux native minimize/close buttons.
        #[allow(unused_mut)]
        let mut right = h_flex().h_full().items_center().gap(px(2.0)).child(
            div()
                .id("chrome-theme-cycle")
                .h(px(28.0))
                .w(px(28.0))
                .mr(px(4.0))
                .rounded(px(7.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(pal.card_hover))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cycle_theme_mode(window, cx);
                }))
                .child(
                    theme::icon(theme_icon)
                        .size(px(14.0))
                        .text_color(pal.text_secondary),
                ),
        );

        #[cfg(target_os = "windows")]
        {
            right = right
                .child(
                    div()
                        .id("chrome-win-min")
                        .h_full()
                        .w(px(38.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Min)
                        .hover(move |s| s.bg(pal.card_hover))
                        .child(
                            theme::icon(AppIcon::WindowMinimize)
                                .size(px(13.0))
                                .text_color(pal.text_secondary),
                        ),
                )
                .child(
                    div()
                        .id("chrome-win-close")
                        .h_full()
                        .w(px(38.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Close)
                        .hover(move |s| s.bg(pal.red_soft))
                        .child(
                            theme::icon(AppIcon::WindowClose)
                                .size(px(13.0))
                                .text_color(pal.text_secondary),
                        ),
                );
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            right = right
                .child(
                    div()
                        .id("chrome-lin-min")
                        .h_full()
                        .w(px(34.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.card_hover))
                        .on_click(|_, window, _| window.minimize_window())
                        .child(
                            theme::icon(AppIcon::Minus)
                                .size(px(13.0))
                                .text_color(pal.text_secondary),
                        ),
                )
                .child(
                    div()
                        .id("chrome-lin-close")
                        .h_full()
                        .w(px(34.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.red))
                        .on_click(|_, window, _| window.remove_window())
                        .child(
                            theme::icon(AppIcon::X)
                                .size(px(13.0))
                                .text_color(pal.text_secondary),
                        ),
                );
        }

        bar.child(left).child(drag_spacer).child(right)
    }

    fn render_sidebar(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let expanded = self.sidebar_expanded;
        let rail_w = if expanded { 172.0 } else { 54.0 };

        let nav_item = |page: NavPage,
                        icon_name: AppIcon,
                        label: &'static str,
                        cx: &mut Context<Self>| {
            let active = self.page == page;
            let mut item = h_flex()
                .id(SharedString::from(format!("nav-{}", page.slug())))
                .relative()
                .w_full()
                .h(px(36.0))
                .px(px(if expanded { 10.0 } else { 0.0 }))
                .rounded(px(9.0))
                .items_center()
                .justify_center()
                .when(expanded, |el| el.justify_start().gap(px(10.0)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.navigate_to(page, window, cx);
                }));

            if active {
                item = item.bg(pal.accent_soft);
            } else {
                item = item.hover(move |s| s.bg(pal.card_hover));
            }

            if active {
                item = item.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(8.0))
                        .bottom(px(8.0))
                        .w(px(3.0))
                        .rounded_full()
                        .bg(pal.accent),
                );
            }

            item = item.child(
                theme::icon(icon_name)
                    .size(px(16.0))
                    .text_color(if active { pal.accent } else { pal.text_secondary }),
            );

            if expanded {
                item = item.child(
                    div()
                        .text_size(px(12.5))
                        .when(active, |el| el.font_semibold())
                        .text_color(if active {
                            pal.accent
                        } else {
                            pal.text_primary
                        })
                        .child(label),
                );
            }

            item
        };

        v_flex()
            .w(px(rail_w))
            .h_full()
            .flex_shrink_0()
            .bg(pal.sidebar_bg)
            .border_r_1()
            .border_color(pal.divider)
            .p(px(8.0))
            .gap(px(4.0))
            .child(nav_item(NavPage::Home, AppIcon::House, "首页", cx))
            .child(
                div()
                    .w_full()
                    .h(px(1.0))
                    .my(px(4.0))
                    .bg(pal.divider),
            )
            .when(expanded, |el| {
                el.child(
                    div()
                        .px(px(10.0))
                        .pb(px(2.0))
                        .text_size(px(10.5))
                        .font_semibold()
                        .text_color(pal.text_muted)
                        .child("设置与管理"),
                )
            })
            .child(nav_item(NavPage::General, AppIcon::Settings, "常规", cx))
            .child(nav_item(
                NavPage::Transfer,
                AppIcon::SlidersHorizontal,
                "传输与剪贴板",
                cx,
            ))
            .child(nav_item(NavPage::Account, AppIcon::User, "小米账号", cx))
            .child(nav_item(NavPage::History, AppIcon::Clock, "传输历史", cx))
            .child(nav_item(
                NavPage::Diagnostics,
                AppIcon::Activity,
                "诊断与日志",
                cx,
            ))
            .child(div().flex_1())
            .child(nav_item(NavPage::About, AppIcon::Info, "关于", cx))
    }
}

impl Render for HyperDropApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.palette(window);

        let body = if self.is_send_window {
            send::render_send_window_body(self, pal, cx).into_any_element()
        } else {
            let content = if self.page == NavPage::Home {
                home::render_home_page(self, pal, cx).into_any_element()
            } else {
                settings::render_settings_page(self, pal, cx)
            };
            h_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.render_sidebar(pal, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scrollbar()
                        .child(content),
                )
                .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(pal.canvas_bg)
            .text_color(pal.text_primary)
            .font_family(theme::preferred_ui_font())
            .child(self.render_chrome_bar(pal, cx))
            .child(body)
    }
}

pub fn run_gui(
    config: AppConfig,
    kind: WindowKind,
    preview_step: Option<u8>,
    instance_guard: Option<InstanceGuard>,
) -> Result<()> {
    let _hold_guard = instance_guard;
    let (win_w, win_h, title, saved_pos) = match &kind {
        WindowKind::Main(page) => {
            let (w, h) = if page.is_settings_section() {
                (MAIN_EXPANDED_W, MAIN_EXPANDED_H)
            } else {
                (MAIN_COMPACT_W, MAIN_COMPACT_H)
            };
            (w, h, MAIN_WINDOW_TITLE, config.settings_window_pos)
        }
        WindowKind::Send { mode, .. } => {
            let h = match mode {
                SendUiMode::ContextMenu => SEND_H_CONTEXT,
                SendUiMode::InApp => SEND_H_INAPP,
            };
            (SEND_W, h, SEND_WINDOW_TITLE, config.send_window_pos)
        }
    };

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            theme::apply_theme(
                config.theme_mode,
                config.accent_color,
                config.card_radius,
                None,
                cx,
            );

            let win_size = size(px(win_w), px(win_h));
            let clamped = saved_pos
                .filter(|_| preview_step.is_none())
                .and_then(|pos| win32_window::clamp_pos_to_virtual_screen(pos, win_w, win_h));
            let window_bounds = match clamped {
                Some([x, y]) => WindowBounds::Windowed(Bounds::new(point(px(x), px(y)), win_size)),
                None => WindowBounds::centered(None, win_size, cx),
            };

            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from(title)),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.0), px(14.0))),
                }),
                window_min_size: Some(size(px(410.0), px(480.0))),
                is_resizable: true,
                is_minimizable: true,
                focus: true,
                show: true,
                ..Default::default()
            };

            let cfg_clone = config.clone();
            let kind_clone = kind.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| {
                    HyperDropApp::new(cfg_clone, kind_clone, preview_step, window, cx)
                });
                let weak = view.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    if let Some(ent) = weak.upgrade() {
                        ent.update(cx, |app, _| {
                            app.persist_window_pos(window);
                            if let Some(d) = &app.daemon
                                && !d.is_remote_ipc
                            {
                                let _ = d.tx.try_send(DaemonCommand::Shutdown);
                            }
                        });
                    }
                    // Closing a GUI window exits only the GUI process; the lightweight
                    // `--daemon` background host stays alive in the system tray / menu bar.
                    cx.quit();
                    true
                });
                view
            })
            .detach_and_log_err(cx);
        });

    drop(_hold_guard);
    Ok(())
}

fn build_dir_presets() -> Vec<(&'static str, PathBuf)> {
    let mut presets = vec![("默认 HyperDrop", hyperdrop_core::paths::default_receive_dir())];
    if let Some(ud) = directories::UserDirs::new() {
        if let Some(dl) = ud.download_dir() {
            presets.push(("下载目录", dl.to_path_buf()));
        }
        if let Some(desk) = ud.desktop_dir() {
            presets.push(("桌面", desk.to_path_buf()));
        }
    }
    presets
}

fn build_preview_fixture() -> (
    Option<AccountRecord>,
    String,
    String,
    Vec<DeviceEndpoint>,
    Vec<(std::net::Ipv4Addr, u16)>,
    Vec<TransferRecord>,
    Option<Arc<Image>>,
) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let demo_acc = AccountRecord {
        id: "demo-pc".into(),
        user_id: "1234567890".into(),
        profile: hyperdrop_core::DeviceProfile::Pc,
        region: hyperdrop_core::ServiceRegion::Cn,
        label: "小米用户".into(),
        avatar_path: None,
    };
    let demo_dev = vec![
        DeviceEndpoint {
            local_ip: std::net::Ipv4Addr::new(192, 168, 1, 10),
            ip: std::net::Ipv4Addr::new(192, 168, 1, 24),
            port: 51888,
            name: "Xiaomi 17 Pro".into(),
            device_type: 1,
            instance: "demo1".into(),
        },
        DeviceEndpoint {
            local_ip: std::net::Ipv4Addr::new(192, 168, 1, 10),
            ip: std::net::Ipv4Addr::new(192, 168, 1, 25),
            port: 51888,
            name: "Xiaomi Pad 7 Pro".into(),
            device_type: 2,
            instance: "demo2".into(),
        },
    ];
    let peers = vec![
        (std::net::Ipv4Addr::new(192, 168, 1, 24), 51888),
        (std::net::Ipv4Addr::new(192, 168, 1, 25), 51888),
    ];
    let sample_dir = Path::new("/tmp");
    let demo_history = vec![
        TransferRecord {
            id: "demo-h1".into(),
            timestamp_secs: now.saturating_sub(180),
            peer_name: "Xiaomi 17 Pro".into(),
            file_name: "IMG_20261221_1420.HEIC".into(),
            path: sample_dir.join("IMG_20261221_1420.HEIC"),
            file_count: 3,
            bytes: 14_820_000,
            is_sent: false,
            failed: false,
            error: String::new(),
        },
        TransferRecord {
            id: "demo-h2".into(),
            timestamp_secs: now.saturating_sub(1400),
            peer_name: "Xiaomi Pad 7 Pro".into(),
            file_name: "产品设计评审.pdf".into(),
            path: sample_dir.join("产品设计评审.pdf"),
            file_count: 1,
            bytes: 5_240_000,
            is_sent: true,
            failed: false,
            error: String::new(),
        },
    ];
    let demo_qr =
        theme::build_demo_qr_png().map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
    (
        Some(demo_acc),
        "扫码登录已就绪".into(),
        "已就绪 · 在线 2 台设备".into(),
        demo_dev,
        peers,
        demo_history,
        demo_qr,
    )
}
