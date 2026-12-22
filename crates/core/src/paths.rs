//! Cross-platform application directories and config paths with automatic legacy migration.
use directories::ProjectDirs;
use std::{
    path::{Path, PathBuf},
    sync::Once,
};

static MIGRATE_LEGACY: Once = Once::new();

pub fn project_dirs() -> ProjectDirs {
    let current = ProjectDirs::from("io", "zeroye", "hyperdrop")
        .expect("unable to determine platform application directories");
    MIGRATE_LEGACY.call_once(|| {
        if let Some(legacy) = ProjectDirs::from("io", "aurum807", "mi-hyperconnect-lite") {
            migrate_legacy_dirs(
                legacy.config_dir(),
                legacy.data_local_dir(),
                current.config_dir(),
                current.data_local_dir(),
            );
        }
    });
    current
}

/// Non-destructively copy legacy `mi-hyperconnect-lite` config, credentials, and cached avatars
/// into the new `hyperdrop` directory on first run so existing users never lose login state.
fn migrate_legacy_dirs(
    legacy_cfg_dir: &Path,
    legacy_data_dir: &Path,
    new_cfg_dir: &Path,
    new_data_dir: &Path,
) {
    let legacy_cfg = legacy_cfg_dir.join("config.json");
    let new_cfg = new_cfg_dir.join("config.json");
    if legacy_cfg.is_file() && !new_cfg.exists() {
        let _ = std::fs::create_dir_all(new_cfg_dir);
        let _ = std::fs::copy(&legacy_cfg, &new_cfg);
    }

    let legacy_accounts = legacy_data_dir.join("accounts");
    let new_accounts = new_data_dir.join("accounts");
    if legacy_accounts.is_dir() && !dir_has_entries(&new_accounts) {
        let _ = copy_dir_recursive(&legacy_accounts, &new_accounts);
    }

    let legacy_icons = legacy_data_dir.join("icons");
    let new_icons = new_data_dir.join("icons");
    if legacy_icons.is_dir() && !dir_has_entries(&new_icons) {
        let _ = copy_dir_recursive(&legacy_icons, &new_icons);
    }
}

fn dir_has_entries(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .and_then(|mut it| it.next())
        .is_some()
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if ty.is_file() && !dst_path.exists() {
            let _ = std::fs::copy(&src_path, &dst_path);
        }
    }
    Ok(())
}

pub fn config_dir() -> PathBuf {
    project_dirs().config_dir().to_path_buf()
}

pub fn data_dir() -> PathBuf {
    project_dirs().data_local_dir().to_path_buf()
}

pub fn accounts_dir() -> PathBuf {
    data_dir().join("accounts")
}

pub fn icons_cache_dir() -> PathBuf {
    data_dir().join("icons")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn history_file() -> PathBuf {
    data_dir().join("history.json")
}

pub fn default_receive_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| data_dir().join("Received"))
        .join("HyperDrop")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_config_and_accounts_migrate_without_overwriting() {
        let root = std::env::temp_dir().join(format!(
            "hyperdrop_migrate_test_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let legacy_cfg = root.join("legacy_cfg");
        let legacy_data = root.join("legacy_data");
        let new_cfg = root.join("new_cfg");
        let new_data = root.join("new_data");

        std::fs::create_dir_all(&legacy_cfg).unwrap();
        std::fs::create_dir_all(legacy_data.join("accounts")).unwrap();
        std::fs::create_dir_all(legacy_data.join("icons")).unwrap();
        std::fs::write(legacy_cfg.join("config.json"), r#"{"setup_completed":true}"#).unwrap();
        std::fs::write(legacy_data.join("accounts").join("active.json"), r#"{"id":"u1"}"#).unwrap();
        std::fs::write(legacy_data.join("icons").join("avatar.png"), b"png").unwrap();

        migrate_legacy_dirs(&legacy_cfg, &legacy_data, &new_cfg, &new_data);

        assert_eq!(
            std::fs::read_to_string(new_cfg.join("config.json")).unwrap(),
            r#"{"setup_completed":true}"#
        );
        assert_eq!(
            std::fs::read_to_string(new_data.join("accounts").join("active.json")).unwrap(),
            r#"{"id":"u1"}"#
        );
        assert_eq!(
            std::fs::read(new_data.join("icons").join("avatar.png")).unwrap(),
            b"png"
        );

        // Subsequent migration must not overwrite newer user config.
        std::fs::write(new_cfg.join("config.json"), r#"{"setup_completed":false}"#).unwrap();
        migrate_legacy_dirs(&legacy_cfg, &legacy_data, &new_cfg, &new_data);
        assert_eq!(
            std::fs::read_to_string(new_cfg.join("config.json")).unwrap(),
            r#"{"setup_completed":false}"#
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
