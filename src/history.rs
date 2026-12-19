use crate::cleaner::CleanDetail;
use crate::scanner::format_size;
use chrono::{Datelike, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_HISTORY_SESSIONS: usize = 100;

const MONTHS_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub size_freed: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub deleted_files: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub timestamp: String,
    #[serde(default)]
    pub formatted_date: String,
    #[serde(default)]
    pub formatted_time: String,
    #[serde(default)]
    pub total_freed_bytes: u64,
    #[serde(default)]
    pub total_freed_formatted: String,
    #[serde(default)]
    pub deleted_files: u64,
    #[serde(default)]
    pub deleted_folders: u64,
    #[serde(default)]
    pub skipped_locked_files: u64,
    #[serde(default)]
    pub used_recycle_bin: bool,
    #[serde(default)]
    pub items: Vec<HistoryItem>,
}

#[derive(Debug, Clone, Default)]
pub struct HistorySummary {
    pub entries: Vec<HistoryEntry>,
    #[allow(dead_code)]
    pub total_all_time_bytes: u64,
    pub total_all_time_formatted: String,
    pub total_files_cleaned: u64,
    pub total_sessions: usize,
}

impl HistorySummary {
    pub fn from_entries(entries: Vec<HistoryEntry>) -> Self {
        let total_all_time_bytes: u64 = entries
            .iter()
            .map(|e| e.total_freed_bytes)
            .fold(0u64, u64::saturating_add);
        let total_files_cleaned: u64 = entries
            .iter()
            .map(|e| e.deleted_files)
            .fold(0u64, u64::saturating_add);
        let total_sessions = entries.len();

        Self {
            entries,
            total_all_time_bytes,
            total_all_time_formatted: format_size(total_all_time_bytes),
            total_files_cleaned,
            total_sessions,
        }
    }
}

/// Resolve the default location of `cleanup_history.json`:
/// prefers next to the executable (so portable `DiskLens.exe` keeps its history in the app folder),
/// falling back to the current working directory if an existing history file lives there.
pub fn default_history_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let beside_exe = dir.join("cleanup_history.json");
        if beside_exe.exists() {
            return beside_exe;
        }
        // When running under `target/debug` or `target/release`, prefer workspace cwd if present.
        let in_target = dir
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case("target"));
        if !in_target {
            return beside_exe;
        }
    }
    PathBuf::from("cleanup_history.json")
}

pub fn load_history_from(path: &Path) -> Vec<HistoryEntry> {
    if !path.exists() {
        return Vec::new();
    }
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<Vec<HistoryEntry>>(&raw).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_history_to(path: &Path, entries: &[HistoryEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating history dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Failed serializing history: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed writing history file: {e}"))
}

pub fn record_cleanup_session_to(
    path: &Path,
    total_freed_bytes: u64,
    total_freed_formatted: &str,
    deleted_files: u64,
    deleted_folders: u64,
    skipped_count: u64,
    used_recycle_bin: bool,
    details: &[CleanDetail],
) -> Result<HistoryEntry, String> {
    let now = Local::now();
    let month_idx = (now.month().saturating_sub(1) as usize).min(11);
    let formatted_date = format!("{} {} {}", now.day(), MONTHS_ID[month_idx], now.year());
    let formatted_time = now.format("%H:%M:%S").to_string();

    let items: Vec<HistoryItem> = details
        .iter()
        .map(|d| {
            let p = Path::new(&d.path);
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d.path.clone());
            HistoryItem {
                name,
                path: d.path.clone(),
                size_freed: d.bytes_freed_formatted.clone(),
                status: d.status.clone(),
                deleted_files: d.deleted_files,
            }
        })
        .collect();

    let entry = HistoryEntry {
        id: format!("clean_{}", now.timestamp()),
        timestamp: now.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
        formatted_date,
        formatted_time,
        total_freed_bytes,
        total_freed_formatted: total_freed_formatted.to_string(),
        deleted_files,
        deleted_folders,
        skipped_locked_files: skipped_count,
        used_recycle_bin,
        items,
    };

    let mut history = load_history_from(path);
    history.insert(0, entry.clone());
    history.truncate(MAX_HISTORY_SESSIONS);
    save_history_to(path, &history)?;
    Ok(entry)
}

pub fn clear_history_at(path: &Path) -> Result<(), String> {
    save_history_to(path, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn history_round_trip_and_summary_calculation() {
        let dir = tempdir().expect("tempdir");
        let file = dir.path().join("cleanup_history.json");

        let details = vec![CleanDetail {
            status: "success".to_string(),
            path: "C:\\Users\\Alice\\AppData\\Local\\Temp".to_string(),
            bytes_freed: 1_048_576,
            bytes_freed_formatted: "1.00 MB".to_string(),
            deleted_files: 42,
            deleted_folders: 3,
            skipped_locked_items: 1,
            errors: Vec::new(),
        }];

        let entry = record_cleanup_session_to(
            &file,
            1_048_576,
            "1.00 MB",
            42,
            3,
            1,
            true,
            &details,
        )
        .expect("record session");

        assert!(entry.id.starts_with("clean_"));
        assert_eq!(entry.items.len(), 1);
        assert_eq!(entry.items[0].name, "Temp");

        let loaded = load_history_from(&file);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0], entry);

        let summary = HistorySummary::from_entries(loaded);
        assert_eq!(summary.total_all_time_bytes, 1_048_576);
        assert_eq!(summary.total_all_time_formatted, "1.00 MB");
        assert_eq!(summary.total_files_cleaned, 42);
        assert_eq!(summary.total_sessions, 1);

        clear_history_at(&file).expect("clear");
        assert!(load_history_from(&file).is_empty());
    }

    #[test]
    fn parses_legacy_python_cleanup_history_json() {
        let legacy_json = r#"[
          {
            "id": "clean_1795667550",
            "timestamp": "2026-11-26T11:32:30.227538",
            "formatted_date": "26 November 2026",
            "formatted_time": "11:32:30",
            "total_freed_bytes": 10699207538,
            "total_freed_formatted": "9.96 GB",
            "deleted_files": 5000,
            "deleted_folders": 275,
            "skipped_locked_files": 0,
            "used_recycle_bin": false,
            "items": [
              {
                "name": "DeliveryOptimization",
                "path": "D:\\DeliveryOptimization",
                "size_freed": "4.97 GB",
                "status": "success",
                "deleted_files": 150
              }
            ]
          }
        ]"#;

        let entries: Vec<HistoryEntry> =
            serde_json::from_str(legacy_json).expect("legacy JSON must parse cleanly");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].total_freed_bytes, 10_699_207_538);
        assert_eq!(entries[0].items[0].name, "DeliveryOptimization");
        assert!(!entries[0].used_recycle_bin);
    }
}
