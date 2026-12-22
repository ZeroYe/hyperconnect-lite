//! Persisted application preferences shared across macOS and Windows.
use crate::{Result, common::write_private_file_sync, paths};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrayOpenMode {
    #[default]
    DoubleClick,
    RightClick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    #[default]
    Teal,
    Blue,
    Indigo,
    Rose,
    Graphite,
}

impl AccentColor {
    pub const ALL: &'static [AccentColor] = &[
        AccentColor::Teal,
        AccentColor::Blue,
        AccentColor::Indigo,
        AccentColor::Rose,
        AccentColor::Graphite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentColor::Teal => "青绿 · Teal",
            AccentColor::Blue => "蔚蓝 · Blue",
            AccentColor::Indigo => "靛紫 · Indigo",
            AccentColor::Rose => "绯红 · Rose",
            AccentColor::Graphite => "石墨 · Graphite",
        }
    }

    pub fn rgb_hex(self, dark: bool) -> u32 {
        match (self, dark) {
            (AccentColor::Teal, false) => 0x0F766E,
            (AccentColor::Teal, true) => 0x14B8A6,
            (AccentColor::Blue, false) => 0x0067C0,
            (AccentColor::Blue, true) => 0x3B82F6,
            (AccentColor::Indigo, false) => 0x4F46E5,
            (AccentColor::Indigo, true) => 0x818CF8,
            (AccentColor::Rose, false) => 0xBE123C,
            (AccentColor::Rose, true) => 0xFB7185,
            (AccentColor::Graphite, false) => 0x1F2937,
            (AccentColor::Graphite, true) => 0x94A3B8,
        }
    }
}

fn default_card_radius() -> u8 {
    12
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub receive_dir: PathBuf,
    pub auto_start: bool,
    pub show_tray_icon: bool,
    /// Legacy setting retained for backward JSON compatibility.
    pub tray_open_mode: TrayOpenMode,
    pub theme_mode: ThemePreference,
    pub accent_color: AccentColor,
    #[serde(default = "default_card_radius")]
    pub card_radius: u8,
    pub prefer_list_view: bool,
    pub clipboard_sync_enabled: bool,
    pub auto_accept_incoming: bool,
    pub show_transfer_popup: bool,
    pub show_clipboard_popup: bool,
    pub auto_open_folder_on_receive: bool,
    pub show_shell_menu: bool,
    pub setup_completed: bool,
    pub device_name: String,
    pub settings_window_pos: Option<[f32; 2]>,
    pub send_window_pos: Option<[f32; 2]>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| {
                if cfg!(target_os = "windows") {
                    "Windows PC".into()
                } else if cfg!(target_os = "macos") {
                    "Mac".into()
                } else {
                    "Desktop PC".into()
                }
            });
        Self {
            receive_dir: paths::default_receive_dir(),
            auto_start: true,
            show_tray_icon: true,
            tray_open_mode: TrayOpenMode::DoubleClick,
            theme_mode: ThemePreference::System,
            accent_color: AccentColor::Teal,
            card_radius: default_card_radius(),
            prefer_list_view: false,
            clipboard_sync_enabled: true,
            auto_accept_incoming: false,
            show_transfer_popup: true,
            show_clipboard_popup: true,
            auto_open_folder_on_receive: false,
            show_shell_menu: true,
            setup_completed: true,
            device_name: host,
            settings_window_pos: None,
            send_window_pos: None,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = paths::config_file();
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        write_private_file_sync(&paths::config_file(), &json)
    }

    /// Persist only one window's saved position without clobbering concurrent changes
    /// made by another GUI process (e.g. Main vs SendFiles).
    pub fn save_window_pos(is_send: bool, pos: [f32; 2]) -> Result<()> {
        let mut latest = Self::load();
        if is_send {
            latest.send_window_pos = Some(pos);
        } else {
            latest.settings_window_pos = Some(pos);
        }
        latest.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_json_defaults_new_fields() {
        let legacy = r#"{"auto_start":false,"show_tray_icon":true,"device_name":"TestPC"}"#;
        let cfg: AppConfig = serde_json::from_str(legacy).unwrap();
        assert!(!cfg.auto_start);
        assert!(cfg.show_tray_icon);
        assert_eq!(cfg.tray_open_mode, TrayOpenMode::DoubleClick);
        assert_eq!(cfg.theme_mode, ThemePreference::System);
        assert_eq!(cfg.accent_color, AccentColor::Teal);
        assert_eq!(cfg.card_radius, 12);
        assert_eq!(cfg.device_name, "TestPC");
    }

    #[test]
    fn config_appearance_roundtrips_snake_case() {
        let mut cfg = AppConfig::default();
        cfg.theme_mode = ThemePreference::Dark;
        cfg.accent_color = AccentColor::Indigo;
        cfg.card_radius = 16;
        cfg.prefer_list_view = true;
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"dark\""));
        assert!(json.contains("\"indigo\""));
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.theme_mode, ThemePreference::Dark);
        assert_eq!(decoded.accent_color, AccentColor::Indigo);
        assert_eq!(decoded.card_radius, 16);
        assert!(decoded.prefer_list_view);
    }
}
