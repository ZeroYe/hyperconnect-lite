//! Refactored GPUI + gpui-kit desktop UI for macOS and Windows.
//! Pure Rust, zero WebView, event-driven daemon IPC, Light/Dark theme support.

mod modals;
mod screens;
mod theme;

use crate::{
    daemon::{DaemonCommand, DaemonEvent, DaemonHandle, TransferSnapshot, WakeCallback},
    diagnostics::{self, DiagnosticReport},
    tray::{AppTray, TrayAction},
    win32_window,
};
use anyhow::Result;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, Image, ImageFormat, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, TaskExt as _,
    Window, WindowBounds, WindowOptions, div, point, px, size,
    component::{
        Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
};
use hyperdrop_core::{
    AccountRecord, AppConfig,
    config::{ThemePreference, TrayOpenMode},
    discovery::DeviceEndpoint,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};
use theme::{AppAssets, AppIcon, Palette};

pub const WIN_W: f32 = 480.0;
pub const WIN_H_LOGIN: f32 = 580.0;
pub const WIN_H_SETTINGS: f32 = 720.0;
pub const WIN_H_LAUNCH: f32 = 600.0;
pub const WIN_H_SEND: f32 = 560.0;
pub const WIN_H_SEND_CONTEXT: f32 = 470.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SendUiMode {
    /// Launched from OS right-click / SendTo with preselected files (compact view).
    ContextMenu,
    /// Launched from Settings / Tray or transitioned after a right-click send completes.
    InApp,
}

impl SendUiMode {
    pub fn window_height(self) -> f32 {
        match self {
            SendUiMode::ContextMenu => WIN_H_SEND_CONTEXT,
            SendUiMode::InApp => WIN_H_SEND,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Login,
    Settings,
    Launch,
    SendFiles,
}

impl Screen {
    pub fn window_height(self) -> f32 {
        match self {
            Screen::Login => WIN_H_LOGIN,
            Screen::Settings => WIN_H_SETTINGS,
            Screen::Launch => WIN_H_LAUNCH,
            Screen::SendFiles => WIN_H_SEND,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveModal {
    None,
    Devices,
    Logs,
    Diagnostics,
}

pub struct MiApp {
    pub(crate) screen: Screen,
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
    pub(crate) send_queue: Vec<PathBuf>,
    pub(crate) send_mode: SendUiMode,
    pub(crate) send_awaiting_result: bool,
    pub(crate) send_result_overlay: Option<(bool, String)>,
    pub(crate) transfer: Option<TransferSnapshot>,
    pub(crate) logs: VecDeque<String>,
    pub(crate) daemon: Option<DaemonHandle>,
    pub(crate) preview_mode: bool,
    pub(crate) feature_hub_mode: bool,
    pub(crate) tray: Option<AppTray>,
    pub(crate) tray_state_mode: TrayOpenMode,
    pub(crate) active_modal: ActiveModal,
    pub(crate) diag_report: Option<DiagnosticReport>,
    pub(crate) diag_copied: bool,
    pub(crate) path_input: Entity<InputState>,
    pub(crate) dir_presets: Vec<(&'static str, PathBuf)>,
    pub(crate) dir_exists: bool,
    pub(crate) window_visible: Arc<AtomicBool>,
    pub(crate) last_window_h: f32,
    pub(crate) last_outer_pos: Option<[f32; 2]>,
    _subscriptions: Vec<Subscription>,
    _bg_tasks: Vec<Task<()>>,
}

impl MiApp {
    pub fn new(
        config: AppConfig,
        initial_screen: Screen,
        preview_step: Option<u8>,
        initial_send_files: Vec<PathBuf>,
        send_mode: SendUiMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        theme::apply_theme(config.theme_mode, Some(window), cx);

        let preview_mode = preview_step.is_some();
        let feature_hub_mode = if preview_step == Some(4) {
            true
        } else {
            config.setup_completed && preview_step.is_none()
        };
        let initial_path = config.receive_dir.display().to_string();

        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("选择或输入接收文件夹路径")
                .default_value(initial_path)
        });

        let mut subscriptions = vec![cx.subscribe_in(&path_input, window, {
            let path_input = path_input.clone();
            move |this, _, ev: &InputEvent, _window, cx| match ev {
                InputEvent::Change => {
                    let val = path_input.read(cx).value().to_string();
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
        })];

        // Keep System theme in sync with OS light/dark appearance switches.
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            if this.config.theme_mode == ThemePreference::System {
                theme::apply_theme(this.config.theme_mode, Some(window), cx);
                cx.notify();
            }
        }));

        let (account, qr_status, session_status, devices, connected_peers, qr_image) =
            if preview_mode {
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
                let demo_qr = screens::build_demo_qr_png().map(|bytes| {
                    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
                });
                (
                    Some(demo_acc),
                    "扫码登录已就绪".into(),
                    "已就绪 · 在线 2 台设备".into(),
                    demo_dev,
                    peers,
                    demo_qr,
                )
            } else {
                (
                    None,
                    "点击下方按钮生成二维码，使用小米手机/平板扫码登录".into(),
                    "等待启动".into(),
                    Vec::new(),
                    Vec::new(),
                    None,
                )
            };

        let (wake_tx, mut wake_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let wake_cb: WakeCallback = Arc::new(move || {
            let _ = wake_tx.send(());
        });

        let window_visible = Arc::new(AtomicBool::new(true));
        let (daemon, tray) = if preview_mode {
            (None, None)
        } else {
            match crate::ipc::ensure_daemon_and_connect(
                wake_cb.clone(),
                initial_screen == Screen::SendFiles,
            ) {
                Ok(h) => {
                    if config.setup_completed {
                        let _ = h.tx.try_send(DaemonCommand::StartService);
                    }
                    // Remote daemon owns the system tray / menu bar icon.
                    (Some(h), None)
                }
                Err(e) => {
                    tracing::warn!("IPC unavailable, falling back to in-process daemon: {e:#}");
                    let h = crate::daemon::spawn_daemon_with_sink(
                        config.clone(),
                        |_| {},
                        Some((wake_cb.clone(), window_visible.clone())),
                    );
                    if config.setup_completed {
                        let _ = h.tx.try_send(DaemonCommand::StartService);
                    }
                    let tr = if config.show_tray_icon {
                        AppTray::new(wake_cb.clone(), config.tray_open_mode).ok()
                    } else {
                        None
                    };
                    (Some(h), tr)
                }
            }
        };

        // Event-driven wakeup loop: 0% idle CPU, instant UI update on every DaemonEvent or TrayAction.
        let mut bg_tasks = Vec::new();
        if !preview_mode {
            let task = cx.spawn_in(window, async move |this, cx| {
                while wake_rx.recv().await.is_some() {
                    // Coalesce burst wakes before updating the entity.
                    while wake_rx.try_recv().is_ok() {}
                    let keep_going = this.update_in(cx, |app, window, cx| {
                        app.drain_events(window, cx);
                        app.poll_in_process_tray(window, cx);
                    });
                    if keep_going.is_err() {
                        break;
                    }
                }
            });
            bg_tasks.push(task);
        }

        let dir_presets = screens::build_dir_presets();
        let dir_exists = config.receive_dir.exists();
        let tray_state_mode = config.tray_open_mode;
        let initial_h = match initial_screen {
            Screen::SendFiles => send_mode.window_height(),
            other => other.window_height(),
        };

        let mut app = Self {
            screen: initial_screen,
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
            send_queue: initial_send_files,
            send_mode,
            send_awaiting_result: false,
            send_result_overlay: None,
            transfer: None,
            logs: VecDeque::from([format!(
                "HyperDrop（澎湃快传）v{}（GPUI 原生界面 · 纯 Rust 协议）已启动",
                env!("CARGO_PKG_VERSION")
            )]),
            daemon,
            preview_mode,
            feature_hub_mode,
            tray,
            tray_state_mode,
            active_modal: if preview_step == Some(4) {
                ActiveModal::Diagnostics
            } else {
                ActiveModal::None
            },
            diag_report: (preview_step == Some(4)).then(diagnostics::demo_report),
            diag_copied: false,
            path_input,
            dir_presets,
            dir_exists,
            window_visible,
            last_window_h: initial_h,
            last_outer_pos: None,
            _subscriptions: subscriptions,
            _bg_tasks: bg_tasks,
        };

        // Drain any events already buffered during IPC handshake.
        app.drain_events(window, cx);
        app
    }

    pub(crate) fn palette(&self, window: &Window) -> Palette {
        let is_dark = theme::resolve_is_dark(self.config.theme_mode, Some(window.appearance()));
        Palette::for_dark(is_dark)
    }

    pub(crate) fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme_mode = match self.config.theme_mode {
            ThemePreference::Light => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::System,
            ThemePreference::System => ThemePreference::Light,
        };
        theme::apply_theme(self.config.theme_mode, Some(window), cx);
        self.save_config();
        cx.notify();
    }

    pub(crate) fn navigate(
        &mut self,
        next: Screen,
        hub_mode: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.screen = next;
        self.feature_hub_mode = hub_mode;
        self.active_modal = ActiveModal::None;
        let h = match next {
            Screen::SendFiles => self.send_mode.window_height(),
            other => other.window_height(),
        };
        self.sync_window_height(h, window);
        let title = if next == Screen::SendFiles {
            "发送文件 · HyperDrop"
        } else {
            "HyperDrop · 澎湃快传"
        };
        window.set_window_title(title);
        cx.notify();
    }

    pub(crate) fn sync_window_height(&mut self, h: f32, window: &mut Window) {
        if (self.last_window_h - h).abs() > 1.0 {
            self.last_window_h = h;
            window.resize(size(px(WIN_W), px(h)));
        }
    }

    pub(crate) fn persist_window_pos(&mut self, window: &Window) {
        if self.preview_mode {
            return;
        }
        let bounds = window.bounds();
        let pos = [f32::from(bounds.origin.x), f32::from(bounds.origin.y)];
        if !pos[0].is_finite() || !pos[1].is_finite() {
            return;
        }
        let moved = self
            .last_outer_pos
            .is_none_or(|p| (p[0] - pos[0]).abs() > 1.0 || (p[1] - pos[1]).abs() > 1.0);
        if !moved {
            return;
        }
        self.last_outer_pos = Some(pos);
        let is_send = self.screen == Screen::SendFiles;
        if is_send {
            self.config.send_window_pos = Some(pos);
        } else {
            self.config.settings_window_pos = Some(pos);
        }
        if let Some(d) = &self.daemon {
            let _ = d
                .tx
                .try_send(DaemonCommand::UpdateWindowPos { is_send, pos });
        } else {
            let _ = AppConfig::save_window_pos(is_send, pos);
        }
    }

    pub(crate) fn save_config(&mut self) {
        self.dir_exists = self.config.receive_dir.exists();
        if let Some(d) = &self.daemon {
            let _ = d
                .tx
                .try_send(DaemonCommand::UpdateConfig(self.config.clone()));
        } else if !self.preview_mode {
            let cfg = self.config.clone();
            std::thread::spawn(move || {
                let _ = cfg.save();
            });
        }
        let is_remote = self.daemon.as_ref().is_some_and(|d| d.is_remote_ipc);
        if !is_remote {
            if let Some(tray) = &self.tray {
                if self.tray_state_mode != self.config.tray_open_mode {
                    self.tray_state_mode = self.config.tray_open_mode;
                    tray.set_mode(self.config.tray_open_mode);
                }
                tray.set_visible(self.config.show_tray_icon);
            }
        }
    }

    pub(crate) fn set_receive_dir(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let display = dir.display().to_string();
        self.config.receive_dir = dir;
        self.path_input
            .update(cx, |s, cx| s.set_value(display, window, cx));
        self.save_config();
        cx.notify();
    }

    pub(crate) fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist_window_pos(window);
        // Never shut down the remote background daemon when closing Settings/Send GUI!
        if let Some(d) = &self.daemon
            && !d.is_remote_ipc
        {
            let _ = d.tx.try_send(DaemonCommand::Shutdown);
        }
        window.remove_window();
        cx.quit();
    }

    pub(crate) fn quit_application(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist_window_pos(window);
        if let Some(d) = &self.daemon {
            let _ = d.tx.try_send(DaemonCommand::Shutdown);
        }
        window.remove_window();
        cx.quit();
    }

    pub(crate) fn trigger_send_overlay(
        &mut self,
        success: bool,
        detail: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.send_result_overlay = Some((success, detail));
        self.send_queue.clear();
        cx.notify();
        let dismiss = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.send_result_overlay = None;
                app.transfer = None;
                if app.send_mode == SendUiMode::ContextMenu {
                    app.send_mode = SendUiMode::InApp;
                    app.sync_window_height(app.send_mode.window_height(), window);
                }
                cx.notify();
            });
        });
        self._bg_tasks.push(dismiss);
    }

    fn drain_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(daemon) = &self.daemon else {
            return;
        };
        let mut pending_avatar: Option<PathBuf> = None;
        let mut overlay_trigger: Option<(bool, String)> = None;
        let mut changed = false;

        while let Ok(ev) = daemon.rx.try_recv() {
            changed = true;
            match ev {
                DaemonEvent::AccountUpdated(rec) => {
                    pending_avatar = rec.as_ref().and_then(|r| r.avatar_path.clone());
                    if rec.is_some() {
                        self.show_qr_panel = false;
                        self.qr_image = None;
                    }
                    self.account = rec;
                }
                DaemonEvent::QrReady { png_bytes } => {
                    self.qr_image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png_bytes)));
                }
                DaemonEvent::QrStatus(s) => self.qr_status = s,
                DaemonEvent::DevicesUpdated(list) => self.devices = list,
                DaemonEvent::ConnectedPeersUpdated(keys) => self.connected_peers = keys,
                DaemonEvent::AppendSendFiles(paths) => {
                    if self.screen == Screen::SendFiles {
                        for p in paths {
                            if !self.send_queue.contains(&p) {
                                self.send_queue.push(p);
                            }
                        }
                    }
                }
                DaemonEvent::SessionState(s) => self.session_status = s,
                DaemonEvent::TransferUpdated(t) => {
                    if let Some(ref tr) = t
                        && self.screen == Screen::SendFiles
                        && self.send_awaiting_result
                        && tr.done
                        && tr.direction.starts_with("发送")
                    {
                        self.send_awaiting_result = false;
                        let detail = if tr.failed {
                            tr.status.clone()
                        } else {
                            tr.direction.clone()
                        };
                        overlay_trigger = Some((!tr.failed, detail));
                    }
                    self.transfer = t;
                }
                DaemonEvent::ClipboardToast { .. } => {}
                DaemonEvent::Log(line) => {
                    self.logs.push_back(line);
                    while self.logs.len() > 120 {
                        self.logs.pop_front();
                    }
                }
            }
        }

        if let Some(path) = pending_avatar
            && self.avatar_loaded_path.as_ref() != Some(&path)
            && let Ok(bytes) = std::fs::read(&path)
            && let Some(png) = screens::build_circular_avatar_png(&bytes, 160)
        {
            self.avatar_image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)));
            self.avatar_loaded_path = Some(path);
            changed = true;
        }

        if let Some((ok, detail)) = overlay_trigger {
            self.trigger_send_overlay(ok, detail, window, cx);
        } else if changed {
            cx.notify();
        }
    }

    fn poll_in_process_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tray) = &self.tray else {
            return;
        };
        let mut actions = Vec::new();
        while let Some(action) = tray.poll_action() {
            actions.push(action);
        }
        for action in actions {
            match action {
                TrayAction::ShowSend => {
                    self.window_visible
                        .store(true, std::sync::atomic::Ordering::Release);
                    self.send_mode = SendUiMode::InApp;
                    self.navigate(Screen::SendFiles, true, window, cx);
                    window.activate_window();
                }
                TrayAction::ShowHub => {
                    self.window_visible
                        .store(true, std::sync::atomic::Ordering::Release);
                    self.navigate(Screen::Settings, true, window, cx);
                    window.activate_window();
                }
                TrayAction::Quit => {
                    self.quit_application(window, cx);
                }
            }
        }
    }

    fn screen_badge_text(&self) -> SharedString {
        match self.screen {
            Screen::Login => format!("v{} · 账号登录", env!("CARGO_PKG_VERSION")),
            Screen::Settings if self.feature_hub_mode => {
                format!("v{} · 功能与设置", env!("CARGO_PKG_VERSION"))
            }
            Screen::Settings => format!("v{} · 偏好设置", env!("CARGO_PKG_VERSION")),
            Screen::Launch => format!("v{} · 启动运行", env!("CARGO_PKG_VERSION")),
            Screen::SendFiles => format!("v{} · 发送文件", env!("CARGO_PKG_VERSION")),
        }
        .into()
    }

    fn theme_toggle_icon(&self, pal: &Palette) -> AppIcon {
        match self.config.theme_mode {
            ThemePreference::Light => AppIcon::Sun,
            ThemePreference::Dark => AppIcon::Moon,
            ThemePreference::System => {
                if pal.is_dark {
                    AppIcon::Moon
                } else {
                    AppIcon::Sun
                }
            }
        }
    }

    fn theme_toggle_tooltip(&self) -> &'static str {
        match self.config.theme_mode {
            ThemePreference::Light => "浅色模式（点击切换深色）",
            ThemePreference::Dark => "深色模式（点击跟随系统）",
            ThemePreference::System => "跟随系统外观（点击切换浅色）",
        }
    }
}

impl Render for MiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.palette(window);
        let subtitle = self.screen_badge_text();
        let theme_icon = self.theme_toggle_icon(&pal);
        let theme_tip = self.theme_toggle_tooltip();

        div()
            .relative()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.text_primary)
            .child(
                v_flex()
                    .size_full()
                    .child(
                        TitleBar::new()
                            .on_close_window(cx.listener(|this, _, window, cx| {
                                this.close_window(window, cx);
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .pr_2()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .size(px(20.))
                                                    .rounded(px(6.))
                                                    .bg(pal.brand)
                                                    .text_color(gpui_kit::white())
                                                    .child(
                                                        theme::icon(AppIcon::MonitorSmartphone)
                                                            .size(px(12.)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(pal.text_primary)
                                                    .child("HyperDrop"),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(2.))
                                                    .rounded(px(999.))
                                                    .bg(pal.surface_subtle)
                                                    .border_1()
                                                    .border_color(pal.border)
                                                    .text_xs()
                                                    .text_color(pal.text_muted)
                                                    .child(subtitle),
                                            )
                                            .child(
                                                Button::new("btn_toggle_theme")
                                                    .ghost()
                                                    .xsmall()
                                                    .icon(theme::icon(theme_icon))
                                                    .tooltip(theme_tip)
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        this.cycle_theme(window, cx);
                                                    })),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(match self.screen {
                                Screen::Login => self.render_login(&pal, window, cx).into_any_element(),
                                Screen::Settings => {
                                    self.render_settings(&pal, window, cx).into_any_element()
                                }
                                Screen::Launch => {
                                    self.render_launch(&pal, window, cx).into_any_element()
                                }
                                Screen::SendFiles => {
                                    self.render_send_files(&pal, window, cx).into_any_element()
                                }
                            }),
                    ),
            )
            .children(self.render_active_modal(&pal, window, cx))
    }
}

/// Launch the GPUI + gpui-kit desktop window for macOS and Windows.
pub fn run_gui(
    config: AppConfig,
    initial_screen: Screen,
    preview_step: Option<u8>,
    initial_send_files: Vec<PathBuf>,
    send_mode: SendUiMode,
    _guard: impl Send + 'static,
) -> Result<()> {
    let title = if initial_screen == Screen::SendFiles {
        "发送文件 · HyperDrop"
    } else {
        "HyperDrop · 澎湃快传"
    };
    let win_h = match initial_screen {
        Screen::SendFiles => send_mode.window_height(),
        other => other.window_height(),
    };
    let saved_pos = if initial_screen == Screen::SendFiles {
        config.send_window_pos
    } else {
        config.settings_window_pos
    };
    let valid_pos =
        saved_pos.and_then(|p| win32_window::clamp_pos_to_virtual_screen(p, WIN_W, win_h));
    let initial_theme = config.theme_mode;

    let app = gpui_kit::application().with_assets(AppAssets);
    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        theme::apply_theme(initial_theme, None, cx);

        let window_bounds = match valid_pos {
            Some([x, y]) => WindowBounds::Windowed(Bounds::new(
                point(px(x), px(y)),
                size(px(WIN_W), px(win_h)),
            )),
            None => WindowBounds::centered(None, size(px(WIN_W), px(win_h)), cx),
        };

        let mut base_opts = TitleBar::window_options();
        if let Some(tb) = base_opts.titlebar.as_mut() {
            tb.title = Some(title.into());
        }

        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            is_resizable: false,
            window_min_size: Some(size(px(WIN_W), px(420.))),
            ..base_opts
        };

        gpui_kit::open_window(options, cx, move |window, cx| {
            let entity = cx.new(|cx| {
                MiApp::new(
                    config,
                    initial_screen,
                    preview_step,
                    initial_send_files,
                    send_mode,
                    window,
                    cx,
                )
            });

            // Persist window coordinates and quit cleanly when closed via macOS traffic light or Alt+F4.
            let weak = entity.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                if let Some(ent) = weak.upgrade() {
                    ent.update(cx, |app, _cx| {
                        app.persist_window_pos(window);
                        if let Some(d) = &app.daemon
                            && !d.is_remote_ipc
                        {
                            let _ = d.tx.try_send(DaemonCommand::Shutdown);
                        }
                    });
                }
                cx.quit();
                true
            });

            entity
        })
        .detach_and_log_err(cx);
    });

    drop(_guard);
    Ok(())
}
