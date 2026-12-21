//! Persistent recent file transfer history (`history.json`) for Home and History views.
use crate::{Result, common::write_private_file_sync, paths};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferRecord {
    pub id: String,
    pub timestamp_secs: u64,
    pub peer_name: String,
    pub file_name: String,
    pub path: PathBuf,
    pub file_count: usize,
    pub bytes: u64,
    pub is_sent: bool,
    pub failed: bool,
    #[serde(default)]
    pub error: String,
}

impl TransferRecord {
    pub fn new(
        peer_name: impl Into<String>,
        file_name: impl Into<String>,
        path: PathBuf,
        file_count: usize,
        bytes: u64,
        is_sent: bool,
        failed: bool,
        error: impl Into<String>,
    ) -> Self {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            timestamp_secs: ts,
            peer_name: peer_name.into(),
            file_name: file_name.into(),
            path,
            file_count: file_count.max(1),
            bytes,
            is_sent,
            failed,
            error: error.into(),
        }
    }

    pub fn display_title(&self) -> String {
        if self.file_count > 1 {
            format!("{} 等 {} 项", self.file_name, self.file_count)
        } else {
            self.file_name.clone()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TransferHistory {
    pub records: Vec<TransferRecord>,
}

impl TransferHistory {
    pub fn load() -> Self {
        Self::load_from(&paths::history_file())
    }

    pub fn load_from(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&paths::history_file())
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_vec_pretty(self)?;
        write_private_file_sync(path, &json)
    }

    pub fn push(&mut self, record: TransferRecord) {
        self.records.insert(0, record);
        if self.records.len() > MAX_HISTORY_ENTRIES {
            self.records.truncate(MAX_HISTORY_ENTRIES);
        }
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_roundtrips_and_caps_at_max_entries() {
        let path = std::env::temp_dir().join(format!(
            "hyperdrop_history_test_{}_{}.json",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let mut hist = TransferHistory::default();
        for i in 0..(MAX_HISTORY_ENTRIES + 15) {
            hist.push(TransferRecord::new(
                "Xiaomi 17 Pro",
                format!("file_{i}.jpg"),
                PathBuf::from(format!("/tmp/file_{i}.jpg")),
                1,
                1024,
                i % 2 == 0,
                false,
                "",
            ));
        }
        assert_eq!(hist.records.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(hist.records[0].file_name, format!("file_{}.jpg", MAX_HISTORY_ENTRIES + 14));

        hist.save_to(&path).unwrap();
        let loaded = TransferHistory::load_from(&path);
        assert_eq!(loaded.records.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(loaded.records[0], hist.records[0]);
        let _ = std::fs::remove_file(&path);
    }
}
