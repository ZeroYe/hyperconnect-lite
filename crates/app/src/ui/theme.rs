//! NekoDrop-inspired Fluent theme palette, user-selectable accent colors,
//! CJK system font resolution, and selectively bundled Lucide SVG icons.
use gpui_kit::{
    App, AssetSource, Hsla, Result, SharedString, Window, WindowAppearance,
    assets::{Assets as BaseAssets, IconName as LucideIcon, icon_assets},
    component::{Colorize as _, Theme, ThemeMode},
    px, rgb,
};
use hyperdrop_core::config::{AccentColor, ThemePreference};
use std::{
    borrow::Cow,
    time::{SystemTime, UNIX_EPOCH},
};

icon_assets!(
    ExtraIcons,
    [
        Activity,
        ArrowDownLeft,
        ArrowUpRight,
        Check,
        ChevronRight,
        CircleAlert,
        CircleCheck,
        Clipboard,
        ClipboardPaste,
        Clock,
        Copy,
        Download,
        ExternalLink,
        File,
        FileText,
        Folder,
        FolderOpen,
        House,
        Info,
        Laptop,
        List,
        LogOut,
        Menu,
        Minus,
        Monitor,
        Moon,
        PanelLeft,
        Plus,
        QrCode,
        Radar,
        RefreshCw,
        Send,
        Settings,
        ShieldCheck,
        SlidersHorizontal,
        Smartphone,
        Sun,
        Tablet,
        Trash,
        TriangleAlert,
        Upload,
        User,
        Wifi,
        WindowClose,
        WindowMinimize,
        X,
        Zap,
    ]
);

/// Combined AssetSource serving gpui-component defaults plus HyperDrop's Lucide icons.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        BaseAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = BaseAssets.list(path)?;
        for extra in ExtraIcons.list(path)? {
            if !items.contains(&extra) {
                items.push(extra);
            }
        }
        Ok(items)
    }
}

pub type AppIcon = LucideIcon;

pub fn icon(name: AppIcon) -> gpui_kit::component::Icon {
    gpui_kit::component::Icon::empty().path(name.path())
}

/// Fluent surface & accent token set inspired by NekoDrop's GPUI desktop client.
#[derive(Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub radius: f32,
    pub canvas_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub card_bg: Hsla,
    pub card_hover: Hsla,
    pub card_subtle: Hsla,
    pub border: Hsla,
    pub divider: Hsla,
    pub radar_ring: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,
    pub accent_fg: Hsla,
    pub green: Hsla,
    pub green_soft: Hsla,
    pub green_border: Hsla,
    pub green_text: Hsla,
    pub amber: Hsla,
    pub amber_soft: Hsla,
    pub amber_border: Hsla,
    pub red: Hsla,
    pub red_soft: Hsla,
    pub red_border: Hsla,
}

impl Palette {
    pub fn build(is_dark: bool, accent_kind: AccentColor, card_radius: u8) -> Self {
        let radius = card_radius.clamp(6, 20) as f32;
        let accent: Hsla = rgb(accent_kind.rgb_hex(is_dark)).into();
        let accent_hover = if is_dark {
            accent.lighten(0.08)
        } else {
            accent.darken(0.08)
        };
        let accent_soft = if is_dark {
            accent.opacity(0.18)
        } else {
            accent.opacity(0.11)
        };
        let accent_border = if is_dark {
            accent.opacity(0.42)
        } else {
            accent.opacity(0.32)
        };
        let accent_fg: Hsla = if is_dark && matches!(accent_kind, AccentColor::Graphite) {
            rgb(0x0F172A).into()
        } else {
            rgb(0xFFFFFF).into()
        };

        if is_dark {
            Self {
                is_dark: true,
                radius,
                canvas_bg: rgb(0x111622).into(),
                sidebar_bg: rgb(0x0D121C).into(),
                card_bg: rgb(0x182030).into(),
                card_hover: rgb(0x202A3E).into(),
                card_subtle: rgb(0x141B29).into(),
                border: rgb(0x263246).into(),
                divider: rgb(0x1F2A3C).into(),
                radar_ring: Hsla::from(rgb(0x64748B)).opacity(0.28),
                text_primary: rgb(0xF3F6FA).into(),
                text_secondary: rgb(0xB8C3D4).into(),
                text_muted: rgb(0x7E8DA3).into(),
                accent,
                accent_hover,
                accent_soft,
                accent_border,
                accent_fg,
                green: rgb(0x22C55E).into(),
                green_soft: Hsla::from(rgb(0x15803D)).opacity(0.22),
                green_border: Hsla::from(rgb(0x4ADE80)).opacity(0.32),
                green_text: rgb(0x86EFAC).into(),
                amber: rgb(0xFBBF24).into(),
                amber_soft: Hsla::from(rgb(0xB45309)).opacity(0.22),
                amber_border: Hsla::from(rgb(0xFCD34D)).opacity(0.32),
                red: rgb(0xF87171).into(),
                red_soft: Hsla::from(rgb(0xB91C1C)).opacity(0.22),
                red_border: Hsla::from(rgb(0xFCA5A5)).opacity(0.32),
            }
        } else {
            Self {
                is_dark: false,
                radius,
                canvas_bg: rgb(0xF3F5F9).into(),
                sidebar_bg: rgb(0xECEFF5).into(),
                card_bg: rgb(0xFDFDFE).into(),
                card_hover: rgb(0xF5F7FA).into(),
                card_subtle: rgb(0xF1F4F8).into(),
                border: rgb(0xE0E4EA).into(),
                divider: rgb(0xE8ECF2).into(),
                radar_ring: Hsla::from(rgb(0x94A3B8)).opacity(0.34),
                text_primary: rgb(0x111827).into(),
                text_secondary: rgb(0x4B5563).into(),
                text_muted: rgb(0x7C8594).into(),
                accent,
                accent_hover,
                accent_soft,
                accent_border,
                accent_fg,
                green: rgb(0x16A34A).into(),
                green_soft: rgb(0xE6F6EC).into(),
                green_border: rgb(0xBBE6CC).into(),
                green_text: rgb(0x15803D).into(),
                amber: rgb(0xB45309).into(),
                amber_soft: rgb(0xFEF3C7).into(),
                amber_border: rgb(0xFDE68A).into(),
                red: rgb(0xDC2626).into(),
                red_soft: rgb(0xFEF2F2).into(),
                red_border: rgb(0xFECACA).into(),
            }
        }
    }
}

pub fn resolve_is_dark(pref: ThemePreference, appearance: Option<WindowAppearance>) -> bool {
    match pref {
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
        ThemePreference::System => matches!(
            appearance,
            Some(WindowAppearance::Dark | WindowAppearance::VibrantDark)
        ),
    }
}

pub fn apply_theme(
    pref: ThemePreference,
    accent: AccentColor,
    card_radius: u8,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let appearance = window.as_ref().map(|w| w.appearance());
    let is_dark = resolve_is_dark(pref, appearance);
    let mode = if is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);

    let pal = Palette::build(is_dark, accent, card_radius);
    let font = preferred_ui_font();
    Theme::update(cx, |theme| {
        theme.font_family = font.into();
        theme.radius = px((pal.radius - 2.0).max(6.0));
        theme.radius_lg = px(pal.radius);
        theme.colors.primary = pal.accent;
        theme.colors.primary_hover = pal.accent_hover;
        theme.colors.primary_active = pal.accent_hover;
        theme.colors.primary_foreground = pal.accent_fg;
        theme.colors.button_primary = pal.accent;
        theme.colors.button_primary_hover = pal.accent_hover;
        theme.colors.button_primary_active = pal.accent_hover;
        theme.colors.button_primary_foreground = pal.accent_fg;
        theme.colors.ring = pal.accent;
        theme.colors.background = pal.canvas_bg;
        theme.colors.border = pal.border;
        theme.colors.muted = pal.card_subtle;
        theme.colors.muted_foreground = pal.text_muted;
        theme.colors.secondary = pal.card_subtle;
        theme.colors.secondary_hover = pal.card_hover;
    });
}

/// Prefer MiSans if installed, falling back gracefully to native Windows / macOS CJK UI fonts.
pub fn preferred_ui_font() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new(r"C:\Windows\Fonts\MiSans-Regular.otf").exists()
            || std::path::Path::new(r"C:\Windows\Fonts\MiSans-Regular.ttf").exists()
        {
            return "MiSans";
        }
        "Microsoft YaHei UI"
    }
    #[cfg(target_os = "macos")]
    {
        if std::path::Path::new("/Library/Fonts/MiSans-Regular.ttf").exists()
            || std::path::Path::new("/Library/Fonts/MiSans-Regular.otf").exists()
        {
            return "MiSans";
        }
        "PingFang SC"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "Noto Sans CJK SC"
    }
}

pub fn device_icon(device_type: u32) -> AppIcon {
    match device_type {
        1 => AppIcon::Smartphone,
        2 => AppIcon::Tablet,
        _ => AppIcon::Laptop,
    }
}

pub fn device_kind_label(device_type: u32) -> &'static str {
    match device_type {
        1 => "手机",
        2 => "平板",
        _ => "设备",
    }
}

pub fn format_relative_time(timestamp_secs: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(timestamp_secs);
    let diff = now.saturating_sub(timestamp_secs);
    if diff < 60 {
        "刚刚".into()
    } else if diff < 3600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86400 {
        format!("{} 小时前", diff / 3600)
    } else {
        format!("{} 天前", diff / 86400)
    }
}

pub fn build_demo_qr_png() -> Option<Vec<u8>> {
    use qrcode::QrCode;
    let code = QrCode::new(b"https://hyperdrop.example.invalid/demo-login").ok()?;
    let img = code
        .render::<image::Luma<u8>>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .build();
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .ok()?;
    Some(buf.into_inner())
}
