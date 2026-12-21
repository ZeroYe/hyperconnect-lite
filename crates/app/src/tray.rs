//! Native cross-platform system tray (Windows) & menu bar (macOS) for HyperDrop.
//! - Windows: Left-click opens/focuses the Main Home (Radar) window; Right-click opens the native context menu.
//! - macOS: Clicking the status bar icon opens the native menu bar menu.
//! Both platforms provide live-synced checkmarks for Clipboard Sync and Auto-Accept Incoming Files.

use crate::icon;
use anyhow::Result;
use std::sync::{Arc, Mutex, Once, mpsc};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::atomic::Ordering;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayState {
    pub show_tray: bool,
    pub clipboard_enabled: bool,
    pub auto_open_folder: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenHome,
    OpenSend,
    OpenSettings,
    OpenDiagnostics,
    ToggleClipboard,
    ToggleAutoOpenFolder,
    Quit,
}

struct SharedTrayDispatch {
    tx: Mutex<Option<mpsc::Sender<TrayAction>>>,
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    menu_ids: Mutex<Option<TrayMenuIds>>,
}

#[derive(Clone)]
struct TrayMenuIds {
    open_home: MenuId,
    open_send: MenuId,
    toggle_clip: MenuId,
    toggle_auto_open: MenuId,
    open_settings: MenuId,
    open_diagnostics: MenuId,
    quit: MenuId,
}

static INIT_HANDLERS: Once = Once::new();
static DISPATCH: std::sync::LazyLock<SharedTrayDispatch> = std::sync::LazyLock::new(|| {
    SharedTrayDispatch {
        tx: Mutex::new(None),
        wake: Mutex::new(None),
        menu_ids: Mutex::new(None),
    }
});

fn dispatch_action(action: TrayAction) {
    if let Ok(guard) = DISPATCH.tx.lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.send(action);
    }
    if let Ok(guard) = DISPATCH.wake.lock()
        && let Some(wake) = guard.as_ref()
    {
        wake();
    }
}

fn should_open_home_on_tray_event(event: &TrayIconEvent) -> bool {
    // On Windows, a single left-click (button release) opens the Home Radar window directly.
    // Right-click is handled natively by tray-icon to pop up the context menu.
    #[cfg(target_os = "windows")]
    {
        matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = event;
        false
    }
}

fn ensure_global_handlers() {
    INIT_HANDLERS.call_once(|| {
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if should_open_home_on_tray_event(&event) {
                dispatch_action(TrayAction::OpenHome);
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let action = DISPATCH
                .menu_ids
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|ids| {
                    if event.id == ids.open_home {
                        Some(TrayAction::OpenHome)
                    } else if event.id == ids.open_send {
                        Some(TrayAction::OpenSend)
                    } else if event.id == ids.toggle_clip {
                        Some(TrayAction::ToggleClipboard)
                    } else if event.id == ids.toggle_auto_open {
                        Some(TrayAction::ToggleAutoOpenFolder)
                    } else if event.id == ids.open_settings {
                        Some(TrayAction::OpenSettings)
                    } else if event.id == ids.open_diagnostics {
                        Some(TrayAction::OpenDiagnostics)
                    } else if event.id == ids.quit {
                        Some(TrayAction::Quit)
                    } else {
                        None
                    }
                });
            if let Some(act) = action {
                dispatch_action(act);
            }
        }));
    });
}

pub struct AppTray {
    tray: TrayIcon,
    rx: mpsc::Receiver<TrayAction>,
    clip_item: CheckMenuItem,
    auto_open_item: CheckMenuItem,
}

impl AppTray {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>, initial: TrayState) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let menu = Menu::new();
        let open_home = MenuItem::new("打开 HyperDrop", true, None);
        let open_send = MenuItem::new("发送文件...", true, None);
        let clip_item = CheckMenuItem::new(
            "跨设备剪贴板同步",
            true,
            initial.clipboard_enabled,
            None,
        );
        let auto_open_item = CheckMenuItem::new(
            "收到文件自动打开目录",
            true,
            initial.auto_open_folder,
            None,
        );
        let open_settings = MenuItem::new("设置...", true, None);
        let open_diagnostics = MenuItem::new("诊断与日志...", true, None);
        let quit = MenuItem::new("退出 HyperDrop", true, None);

        let ids = TrayMenuIds {
            open_home: open_home.id().clone(),
            open_send: open_send.id().clone(),
            toggle_clip: clip_item.id().clone(),
            toggle_auto_open: auto_open_item.id().clone(),
            open_settings: open_settings.id().clone(),
            open_diagnostics: open_diagnostics.id().clone(),
            quit: quit.id().clone(),
        };

        menu.append(&open_home)?;
        menu.append(&open_send)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&clip_item)?;
        menu.append(&auto_open_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&open_settings)?;
        menu.append(&open_diagnostics)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        *DISPATCH.menu_ids.lock().unwrap_or_else(|e| e.into_inner()) = Some(ids);
        *DISPATCH.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        *DISPATCH.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake);
        ensure_global_handlers();

        let (rgba, w, h) = icon::build_brand_rgba(32);
        let tray_icon =
            Icon::from_rgba(rgba, w, h).map_err(|e| anyhow::anyhow!("create tray icon: {e}"))?;

        let tooltip = if cfg!(target_os = "windows") {
            "HyperDrop · 澎湃快传（左键打开 · 右键菜单）"
        } else {
            "HyperDrop · 澎湃快传"
        };

        let tray = TrayIconBuilder::new()
            .with_tooltip(tooltip)
            .with_icon(tray_icon)
            .with_menu(Box::new(menu))
            // Windows: left-click opens Home window, right-click opens native menu.
            // macOS: standard menu bar icon opens menu on click.
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()?;

        if !initial.show_tray {
            let _ = tray.set_visible(false);
        }

        Ok(Self {
            tray,
            rx,
            clip_item,
            auto_open_item,
        })
    }

    pub fn apply_state(&self, state: TrayState) {
        self.clip_item.set_checked(state.clipboard_enabled);
        self.auto_open_item.set_checked(state.auto_open_folder);
        let _ = self.tray.set_visible(state.show_tray);
    }

    pub fn poll_action(&self) -> Option<TrayAction> {
        self.rx.try_recv().ok()
    }
}

/// Convenience helper for daemon mode using a Win32 message loop (0% idle CPU).
#[cfg(target_os = "windows")]
mod win_loop {
    use super::*;

    const WM_APP_TRAY: u32 = 0x8000 + 17;
    static TRAY_LOOP_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    unsafe extern "system" {
        fn PostThreadMessageW(id_thread: u32, msg: u32, wp: usize, lp: isize) -> i32;
    }

    pub fn wake_daemon_tray_loop() {
        let tid = TRAY_LOOP_TID.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_APP_TRAY, 0, 0);
            }
        }
    }

    pub fn run_daemon_tray_loop(
        initial: TrayState,
        state_rx: mpsc::Receiver<TrayState>,
        mut on_action: impl FnMut(TrayAction) + Send + 'static,
    ) {
        #[repr(C)]
        #[derive(Default)]
        struct Point {
            x: i32,
            y: i32,
        }
        #[repr(C)]
        #[derive(Default)]
        struct Msg {
            hwnd: isize,
            message: u32,
            wparam: usize,
            lparam: isize,
            time: u32,
            pt: Point,
            lprivate: u32,
        }
        const PM_REMOVE: u32 = 0x0001;
        const QS_ALLINPUT: u32 = 0x04FF;

        unsafe extern "system" {
            fn GetCurrentThreadId() -> u32;
            fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
            fn TranslateMessage(msg: *const Msg) -> i32;
            fn DispatchMessageW(msg: *const Msg) -> isize;
            fn MsgWaitForMultipleObjectsEx(
                count: u32,
                handles: *const isize,
                ms: u32,
                wake_mask: u32,
                flags: u32,
            ) -> u32;
        }

        let tid = unsafe { GetCurrentThreadId() };
        TRAY_LOOP_TID.store(tid, Ordering::Release);
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_TRAY, 0, 0);
        });
        let mut cur = initial;
        let mut tray: Option<AppTray> = match AppTray::new(wake.clone(), cur) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("[tray] failed to create Windows tray icon: {e:#}");
                None
            }
        };

        let mut msg = Msg::default();
        loop {
            while let Ok(next) = state_rx.try_recv() {
                cur = next;
                if let Some(t) = &tray {
                    t.apply_state(cur);
                } else if cur.show_tray {
                    tray = AppTray::new(wake.clone(), cur).ok();
                }
            }
            unsafe {
                while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if let Some(t) = &tray {
                while let Some(action) = t.poll_action() {
                    let is_quit = action == TrayAction::Quit;
                    tracing::info!("[tray] action={action:?}");
                    on_action(action);
                    if is_quit {
                        return;
                    }
                }
            }
            unsafe {
                let _ = MsgWaitForMultipleObjectsEx(0, core::ptr::null(), 500, QS_ALLINPUT, 0);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac_loop {
    use super::*;
    use core::ffi::{c_char, c_void};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopGetCurrent() -> *mut c_void;
        fn CFRunLoopStop(rl: *mut c_void);
        fn CFRunLoopRunInMode(
            mode: *const c_void,
            seconds: f64,
            return_after_source_handled: u8,
        ) -> i32;
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *const c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    fn init_accessory_nsapp() {
        unsafe {
            let cls = objc_getClass(c"NSApplication".as_ptr());
            if cls.is_null() {
                return;
            }
            let msg_send_ptr = objc_msgSend as *const ();
            let sel_shared = sel_registerName(c"sharedApplication".as_ptr());
            let msg_shared: unsafe extern "C" fn(*const c_void, *const c_void) -> *mut c_void =
                std::mem::transmute(msg_send_ptr);
            let app = msg_shared(cls, sel_shared);
            if app.is_null() {
                return;
            }
            // NSApplicationActivationPolicyAccessory = 1 (menu bar only, no Dock icon).
            let sel_policy = sel_registerName(c"setActivationPolicy:".as_ptr());
            let msg_policy: unsafe extern "C" fn(*mut c_void, *const c_void, isize) -> bool =
                std::mem::transmute(msg_send_ptr);
            let _ = msg_policy(app, sel_policy, 1);

            let sel_finish = sel_registerName(c"finishLaunching".as_ptr());
            let msg_finish: unsafe extern "C" fn(*mut c_void, *const c_void) =
                std::mem::transmute(msg_send_ptr);
            msg_finish(app, sel_finish);
        }
    }

    static MAIN_RUNLOOP: std::sync::atomic::AtomicPtr<c_void> =
        std::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

    pub fn wake_daemon_tray_loop() {
        let rl = MAIN_RUNLOOP.load(Ordering::Acquire);
        if !rl.is_null() {
            unsafe { CFRunLoopStop(rl) };
        }
    }

    pub fn run_daemon_tray_loop(
        initial: TrayState,
        state_rx: mpsc::Receiver<TrayState>,
        mut on_action: impl FnMut(TrayAction) + Send + 'static,
    ) {
        init_accessory_nsapp();
        unsafe {
            MAIN_RUNLOOP.store(CFRunLoopGetCurrent(), Ordering::Release);
        }
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake_daemon_tray_loop);
        let mut cur = initial;
        let mut tray: Option<AppTray> = match AppTray::new(wake.clone(), cur) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("[tray] failed to create macOS status item: {e:#}");
                None
            }
        };

        loop {
            while let Ok(next) = state_rx.try_recv() {
                cur = next;
                if let Some(t) = &tray {
                    t.apply_state(cur);
                } else if cur.show_tray {
                    tray = AppTray::new(wake.clone(), cur).ok();
                }
            }
            if let Some(t) = &tray {
                while let Some(action) = t.poll_action() {
                    let is_quit = action == TrayAction::Quit;
                    on_action(action);
                    if is_quit {
                        return;
                    }
                }
            }
            unsafe {
                let _ = CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.25, 1);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use win_loop::{run_daemon_tray_loop, wake_daemon_tray_loop};

#[cfg(target_os = "macos")]
pub use mac_loop::{run_daemon_tray_loop, wake_daemon_tray_loop};

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn wake_daemon_tray_loop() {}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn run_daemon_tray_loop(
    initial: TrayState,
    state_rx: mpsc::Receiver<TrayState>,
    mut on_action: impl FnMut(TrayAction) + Send + 'static,
) {
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
    let mut cur = initial;
    let mut tray: Option<AppTray> = AppTray::new(wake.clone(), cur).ok();
    loop {
        while let Ok(next) = state_rx.try_recv() {
            cur = next;
            if let Some(t) = &tray {
                t.apply_state(cur);
            } else if cur.show_tray {
                tray = AppTray::new(wake.clone(), cur).ok();
            }
        }
        if let Some(t) = &tray {
            while let Some(action) = t.poll_action() {
                let is_quit = action == TrayAction::Quit;
                on_action(action);
                if is_quit {
                    return;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tray_icon::{Rect, TrayIconId, dpi::PhysicalPosition};

    fn dummy_click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: TrayIconId::new("test"),
            position: PhysicalPosition::new(0.0, 0.0),
            rect: Rect::default(),
            button,
            button_state,
        }
    }

    #[test]
    fn right_click_never_opens_main_window_directly() {
        assert!(!should_open_home_on_tray_event(&dummy_click(
            MouseButton::Right,
            MouseButtonState::Up
        )));
        assert!(!should_open_home_on_tray_event(&dummy_click(
            MouseButton::Right,
            MouseButtonState::Down
        )));
    }
}
