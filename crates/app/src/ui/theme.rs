//! Visual theme, color palette, CJK font loading, and selectively bundled Lucide icon assets.
use gpui_kit::{
    App, AssetSource, Hsla, Result, SharedString, Window, WindowAppearance,
    assets::{Assets as BaseAssets, IconName as LucideIcon, icon_assets},
    component::{Theme, ThemeMode},
    rgb,
};
use hyperdrop_core::config::ThemePreference;
use std::borrow::Cow;

// Bundle only the extra Lucide icons we use alongside gpui-component's default Assets.
icon_assets!(
    ExtraIcons,
    [
        Smartphone,
        Tablet,
        Laptop,
        Send,
        QrCode,
        Upload,
        Wifi,
        Clipboard,
        LogOut,
        ShieldCheck,
        Sparkles,
        MonitorSmartphone,
        Download,
    ]
);

/// Combined AssetSource serving gpui-component's default icons plus our app-specific Lucide icons.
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

/// Re-export the Lucide icon enum for semantic usage across screens and modals.
pub type AppIcon = LucideIcon;

/// Helper to convert an AppIcon into a gpui-component `Icon` element.
pub fn icon(name: AppIcon) -> gpui_kit::component::Icon {
    gpui_kit::component::Icon::empty().path(name.path())
}

/// Semantic color tokens tuned for Xiaomi HyperConnect Light & Dark themes.
#[derive(Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_subtle: Hsla,
    pub border: Hsla,
    pub divider: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub brand: Hsla,
    pub brand_hover: Hsla,
    pub brand_soft: Hsla,
    pub brand_border: Hsla,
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
    pub scrim: Hsla,
}

impl Palette {
    pub fn for_dark(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                bg: rgb(0x0F172A).into(),
                surface: rgb(0x162033).into(),
                surface_hover: rgb(0x1E293B).into(),
                surface_subtle: rgb(0x1E293B).into(),
                border: rgb(0x273549).into(),
                divider: rgb(0x233146).into(),
                text_primary: rgb(0xF8FAFC).into(),
                text_secondary: rgb(0xCBD5E1).into(),
                text_muted: rgb(0x94A3B8).into(),
                brand: rgb(0x3B82F6).into(),
                brand_hover: rgb(0x2563EB).into(),
                brand_soft: Hsla::from(rgb(0x1D4ED8)).opacity(0.20),
                brand_border: Hsla::from(rgb(0x60A5FA)).opacity(0.35),
                green: rgb(0x22C55E).into(),
                green_soft: Hsla::from(rgb(0x15803D)).opacity(0.22),
                green_border: Hsla::from(rgb(0x4ADE80)).opacity(0.30),
                green_text: rgb(0x86EFAC).into(),
                amber: rgb(0xFBBF24).into(),
                amber_soft: Hsla::from(rgb(0xB45309)).opacity(0.22),
                amber_border: Hsla::from(rgb(0xFCD34D)).opacity(0.30),
                red: rgb(0xF87171).into(),
                red_soft: Hsla::from(rgb(0xB91C1C)).opacity(0.22),
                red_border: Hsla::from(rgb(0xFCA5A5)).opacity(0.30),
                scrim: Hsla::from(rgb(0x020617)).opacity(0.62),
            }
        } else {
            Self {
                is_dark: false,
                bg: rgb(0xFFFFFF).into(),
                surface: rgb(0xF8FAFC).into(),
                surface_hover: rgb(0xF1F5F9).into(),
                surface_subtle: rgb(0xF1F5F9).into(),
                border: rgb(0xE2E8F0).into(),
                divider: rgb(0xE8EEF5).into(),
                text_primary: rgb(0x0F172A).into(),
                text_secondary: rgb(0x475569).into(),
                text_muted: rgb(0x64748B).into(),
                brand: rgb(0x1877F2).into(),
                brand_hover: rgb(0x1162CE).into(),
                brand_soft: rgb(0xEFF6FF).into(),
                brand_border: rgb(0xBFDBFE).into(),
                green: rgb(0x16A34A).into(),
                green_soft: rgb(0xE6F7ED).into(),
                green_border: rgb(0xBBE6CC).into(),
                green_text: rgb(0x15803D).into(),
                amber: rgb(0xB45309).into(),
                amber_soft: rgb(0xFEF3C7).into(),
                amber_border: rgb(0xFDE68A).into(),
                red: rgb(0xDC2626).into(),
                red_soft: rgb(0xFEF2F2).into(),
                red_border: rgb(0xFECACA).into(),
                scrim: Hsla::from(rgb(0x0F172A)).opacity(0.34),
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

/// Apply theme mode, HyperConnect brand primary color, and preferred CJK font family.
pub fn apply_theme(pref: ThemePreference, window: Option<&mut Window>, cx: &mut App) {
    let appearance = window.as_ref().map(|w| w.appearance());
    let is_dark = resolve_is_dark(pref, appearance);
    let mode = if is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);

    let pal = Palette::for_dark(is_dark);
    let font = preferred_ui_font();
    let theme = Theme::global_mut(cx);
    theme.font_family = font.into();
    theme.colors.primary = pal.brand;
    theme.colors.primary_hover = pal.brand_hover;
    theme.colors.primary_active = pal.brand_hover;
    theme.colors.background = pal.bg;
    theme.colors.border = pal.border;
    theme.colors.muted = pal.surface;
    theme.colors.muted_foreground = pal.text_muted;
    theme.colors.secondary = pal.surface_subtle;
    theme.colors.secondary_hover = pal.surface_hover;
}

/// Prefer installed MiSans, falling back gracefully to native macOS/Windows system CJK fonts.
fn preferred_ui_font() -> &'static str {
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
