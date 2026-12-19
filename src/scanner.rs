use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use walkdir::WalkDir;

/// Drive metadata and live storage capacity statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveInfo {
    pub letter: String,
    pub path: String,
    pub label: String,
    pub filesystem: String,
    pub drive_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub total_formatted: String,
    pub used_formatted: String,
    pub free_formatted: String,
    pub free_percent: f64,
    pub used_percent: f64,
    pub is_critical: bool,
}

/// Hierarchical representation of a scanned file or directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub size_formatted: String,
    pub percentage: f64,
    pub extension: String,
    pub file_count: u64,
    pub folder_count: u64,
    pub children: Vec<FileNode>,
    pub scan_duration_secs: f64,
    pub cancelled: bool,
}

/// Thread-safe progress tracker shared between background scan threads and the UI.
#[derive(Debug, Default)]
pub struct ScanProgress {
    pub files_scanned: AtomicU64,
    pub dirs_scanned: AtomicU64,
    pub bytes_scanned: AtomicU64,
    pub cancelled: AtomicBool,
    current_path: Mutex<String>,
}

impl ScanProgress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn set_current_path(&self, path: &Path) {
        if let Ok(mut guard) = self.current_path.try_lock() {
            *guard = path.display().to_string();
        }
    }

    pub fn snapshot(&self) -> ScanProgressSnapshot {
        let current_path = self
            .current_path
            .try_lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        ScanProgressSnapshot {
            files_scanned: self.files_scanned.load(Ordering::Relaxed),
            dirs_scanned: self.dirs_scanned.load(Ordering::Relaxed),
            bytes_scanned: self.bytes_scanned.load(Ordering::Relaxed),
            current_path,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgressSnapshot {
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub bytes_scanned: u64,
    pub current_path: String,
}

/// Format raw bytes into a human-readable string (B, KB, MB, GB, TB).
pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.2} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

/// Returns true if a directory metadata represents a symlink or Windows NTFS junction/reparse point.
/// Skipping reparse-point directories prevents infinite recursion and double-counting junctions.
pub fn is_reparse_or_symlink_dir(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.is_dir() && (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Enumerate all connected Windows drives with volume label, filesystem, and free/used capacity.
#[cfg(windows)]
pub fn get_drives_info() -> Vec<DriveInfo> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };

    let mut drives = Vec::new();
    // SAFETY: GetLogicalDrives takes no pointers and returns a bitmask of logical drives.
    let mut bitmask = unsafe { GetLogicalDrives() };

    for idx in 0..26u8 {
        if (bitmask & 1) != 0 {
            let letter = (b'A' + idx) as char;
            let drive_path = format!("{letter}:\\");
            let mut wide_path: Vec<u16> = drive_path.encode_utf16().collect();
            wide_path.push(0);

            // SAFETY: wide_path is a valid NUL-terminated UTF-16 string.
            let drive_type_code = unsafe { GetDriveTypeW(wide_path.as_ptr()) };
            let drive_type = match drive_type_code {
                3 => "Fixed Disk",
                2 => "Removable",
                4 => "Network Drive",
                5 => "CD-ROM",
                6 => "RAM Disk",
                _ => "Drive",
            }
            .to_string();

            let mut free_avail: u64 = 0;
            let mut total_bytes: u64 = 0;
            let mut total_free: u64 = 0;

            // SAFETY: Pointers are valid aligned mutable stack variables and wide_path is NUL-terminated.
            let ok = unsafe {
                GetDiskFreeSpaceExW(
                    wide_path.as_ptr(),
                    &mut free_avail,
                    &mut total_bytes,
                    &mut total_free,
                )
            };

            if ok != 0 {
                let used_bytes = total_bytes.saturating_sub(free_avail);
                let free_pct = if total_bytes > 0 {
                    ((free_avail as f64 / total_bytes as f64) * 100.0 * 100.0).round() / 100.0
                } else {
                    0.0
                };
                let used_pct = if total_bytes > 0 {
                    ((used_bytes as f64 / total_bytes as f64) * 100.0 * 100.0).round() / 100.0
                } else {
                    0.0
                };

                let mut vol_buf = [0u16; 261];
                let mut fs_buf = [0u16; 64];

                // SAFETY: Buffers and their exact element lengths are valid for Win32 output.
                let vol_ok = unsafe {
                    GetVolumeInformationW(
                        wide_path.as_ptr(),
                        vol_buf.as_mut_ptr(),
                        vol_buf.len() as u32,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        fs_buf.as_mut_ptr(),
                        fs_buf.len() as u32,
                    )
                };

                let label = if vol_ok != 0 {
                    let len = vol_buf.iter().position(|&c| c == 0).unwrap_or(vol_buf.len());
                    let s = String::from_utf16_lossy(&vol_buf[..len]);
                    if s.trim().is_empty() {
                        format!("Local Disk ({letter}:)")
                    } else {
                        s
                    }
                } else {
                    format!("Local Disk ({letter}:)")
                };

                let filesystem = if vol_ok != 0 {
                    let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
                    let s = String::from_utf16_lossy(&fs_buf[..len]);
                    if s.trim().is_empty() {
                        "NTFS".to_string()
                    } else {
                        s
                    }
                } else {
                    "NTFS".to_string()
                };

                drives.push(DriveInfo {
                    letter: letter.to_string(),
                    path: drive_path,
                    label,
                    filesystem,
                    drive_type,
                    total_bytes,
                    used_bytes,
                    free_bytes: free_avail,
                    total_formatted: format_size(total_bytes),
                    used_formatted: format_size(used_bytes),
                    free_formatted: format_size(free_avail),
                    free_percent: free_pct,
                    used_percent: used_pct,
                    is_critical: free_pct < 10.0,
                });
            }
        }
        bitmask >>= 1;
    }

    drives
}

#[cfg(not(windows))]
pub fn get_drives_info() -> Vec<DriveInfo> {
    Vec::new()
}

/// Quickly calculate total bytes, file count, and folder count under a folder up to `max_depth`.
/// Skips symlink/reparse directories and tolerates permission errors gracefully.
pub fn calculate_folder_stats(
    folder_path: &Path,
    max_depth: usize,
    progress: Option<&ScanProgress>,
) -> (u64, u64, u64) {
    let Ok(meta) = fs::symlink_metadata(folder_path) else {
        return (0, 0, 0);
    };
    if meta.is_file() {
        let len = meta.len();
        if let Some(p) = progress {
            p.files_scanned.fetch_add(1, Ordering::Relaxed);
            p.bytes_scanned.fetch_add(len, Ordering::Relaxed);
        }
        return (len, 1, 0);
    }
    if is_reparse_or_symlink_dir(&meta) {
        return (0, 0, 0);
    }

    let mut total_bytes: u64 = 0;
    let mut file_count: u64 = 0;
    let mut folder_count: u64 = 0;

    let walker = WalkDir::new(folder_path)
        .follow_links(false)
        .max_depth(max_depth)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if let Ok(m) = entry.metadata() {
                !is_reparse_or_symlink_dir(&m)
            } else {
                false
            }
        });

    for entry_res in walker {
        if let Some(p) = progress
            && p.is_cancelled()
        {
            break;
        }
        let Ok(entry) = entry_res else {
            continue;
        };
        if entry.depth() == 0 {
            continue;
        }
        let Ok(m) = entry.metadata() else {
            continue;
        };
        if m.is_file() {
            let sz = m.len();
            total_bytes = total_bytes.saturating_add(sz);
            file_count += 1;
            if let Some(p) = progress {
                p.files_scanned.fetch_add(1, Ordering::Relaxed);
                p.bytes_scanned.fetch_add(sz, Ordering::Relaxed);
            }
        } else if m.is_dir() {
            folder_count += 1;
            if let Some(p) = progress {
                p.dirs_scanned.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    (total_bytes, file_count, folder_count)
}

/// Convenience helper matching `calculate_folder_size_fast` from the original Python scanner.
pub fn calculate_folder_size_fast(folder_path: &Path, max_depth: usize) -> u64 {
    calculate_folder_stats(folder_path, max_depth, None).0
}

/// Multi-threaded parallel directory tree scanner using Rayon.
/// Expands children up to `max_depth` while computing full recursive sizes beneath leaf nodes.
pub fn scan_directory_tree(
    target_path: &Path,
    max_depth: usize,
    progress: Arc<ScanProgress>,
) -> Result<FileNode, String> {
    if !target_path.exists() {
        return Err(format!("Path does not exist: {}", target_path.display()));
    }

    let start = Instant::now();
    let mut root = scan_node_parallel(target_path, 0, max_depth, &progress);
    root.scan_duration_secs = (start.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    root.cancelled = progress.is_cancelled();
    Ok(root)
}

fn scan_node_parallel(
    current_path: &Path,
    current_depth: usize,
    max_depth: usize,
    progress: &ScanProgress,
) -> FileNode {
    let node_name = current_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| current_path.display().to_string());

    if progress.is_cancelled() {
        return FileNode {
            name: node_name,
            path: current_path.to_path_buf(),
            is_dir: true,
            size_bytes: 0,
            size_formatted: format_size(0),
            percentage: 0.0,
            extension: String::new(),
            file_count: 0,
            folder_count: 0,
            children: Vec::new(),
            scan_duration_secs: 0.0,
            cancelled: true,
        };
    }

    progress.dirs_scanned.fetch_add(1, Ordering::Relaxed);
    progress.set_current_path(current_path);

    let entries: Vec<fs::DirEntry> = match fs::read_dir(current_path) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    };

    // Process direct children in parallel at shallow levels (depth <= 1) for peak throughput.
    let process_entry = |entry: fs::DirEntry| -> Option<(FileNode, u64, u64)> {
        if progress.is_cancelled() {
            return None;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).ok()?;
        let name = entry.file_name().to_string_lossy().to_string();

        if meta.is_file() {
            let size = meta.len();
            progress.files_scanned.fetch_add(1, Ordering::Relaxed);
            progress.bytes_scanned.fetch_add(size, Ordering::Relaxed);

            let extension = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
                .unwrap_or_default();

            let node = FileNode {
                name,
                path,
                is_dir: false,
                size_bytes: size,
                size_formatted: format_size(size),
                percentage: 0.0,
                extension,
                file_count: 1,
                folder_count: 0,
                children: Vec::new(),
                scan_duration_secs: 0.0,
                cancelled: false,
            };
            Some((node, 1, 0))
        } else if meta.is_dir() {
            if is_reparse_or_symlink_dir(&meta) {
                // Show junction/symlink entry as 0 B without recursing into its target.
                let node = FileNode {
                    name,
                    path,
                    is_dir: true,
                    size_bytes: 0,
                    size_formatted: "0 B (Link)".to_string(),
                    percentage: 0.0,
                    extension: String::new(),
                    file_count: 0,
                    folder_count: 0,
                    children: Vec::new(),
                    scan_duration_secs: 0.0,
                    cancelled: false,
                };
                return Some((node, 0, 1));
            }

            if current_depth < max_depth {
                let child_node = scan_node_parallel(&path, current_depth + 1, max_depth, progress);
                let fc = child_node.file_count;
                let dc = child_node.folder_count + 1;
                Some((child_node, fc, dc))
            } else {
                // Leaf folder in tree view: compute full recursive size without retaining deep nodes.
                let (c_size, fc, dc) = calculate_folder_stats(&path, 12, Some(progress));
                let node = FileNode {
                    name,
                    path,
                    is_dir: true,
                    size_bytes: c_size,
                    size_formatted: format_size(c_size),
                    percentage: 0.0,
                    extension: String::new(),
                    file_count: fc,
                    folder_count: dc,
                    children: Vec::new(),
                    scan_duration_secs: 0.0,
                    cancelled: progress.is_cancelled(),
                };
                Some((node, fc, dc + 1))
            }
        } else {
            None
        }
    };

    let processed: Vec<(FileNode, u64, u64)> = if current_depth <= 1 && entries.len() > 2 {
        entries.into_par_iter().filter_map(process_entry).collect()
    } else {
        entries.into_iter().filter_map(process_entry).collect()
    };

    let mut folder_size: u64 = 0;
    let mut total_files: u64 = 0;
    let mut total_folders: u64 = 0;
    let mut children = Vec::with_capacity(processed.len());

    for (child, fc, dc) in processed {
        folder_size = folder_size.saturating_add(child.size_bytes);
        total_files = total_files.saturating_add(fc);
        total_folders = total_folders.saturating_add(dc);
        children.push(child);
    }

    children.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));

    for child in &mut children {
        child.percentage = if folder_size > 0 {
            ((child.size_bytes as f64 / folder_size as f64) * 100.0 * 100.0).round() / 100.0
        } else {
            0.0
        };
    }

    FileNode {
        name: node_name,
        path: current_path.to_path_buf(),
        is_dir: true,
        size_bytes: folder_size,
        size_formatted: format_size(folder_size),
        percentage: 100.0,
        extension: String::new(),
        file_count: total_files,
        folder_count: total_folders,
        children,
        scan_duration_secs: 0.0,
        cancelled: progress.is_cancelled(),
    }
}

/// Open a directory in Windows File Explorer, or highlight a file inside its parent folder.
pub fn open_in_explorer(target: &Path) -> Result<(), String> {
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let result = if target.is_file() {
            Command::new("explorer.exe")
                .raw_arg(format!("/select,\"{}\"", target.display()))
                .spawn()
        } else {
            Command::new("explorer.exe").arg(target).spawn()
        };
        result
            .map(|_| ())
            .map_err(|e| format!("Failed to open Windows Explorer: {e}"))
    }

    #[cfg(not(windows))]
    {
        Err("Explorer integration is only available on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn format_size_covers_all_units() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1024 * 1024), "1.00 MB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_size(1024u64.pow(4)), "1.00 TB");
    }

    #[test]
    fn parallel_scanner_aggregates_and_sorts_descending() {
        let root = tempdir().expect("create temp dir");
        let big_dir = root.path().join("BigFolder");
        let small_dir = root.path().join("SmallFolder");
        let nested = big_dir.join("Nested");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&small_dir).unwrap();

        fs::write(nested.join("video.bin"), vec![1u8; 8000]).unwrap();
        fs::write(big_dir.join("part2.bin"), vec![2u8; 2000]).unwrap();
        fs::write(small_dir.join("note.txt"), vec![3u8; 500]).unwrap();
        fs::write(root.path().join("root.log"), vec![4u8; 1500]).unwrap();

        let progress = ScanProgress::new();
        let tree = scan_directory_tree(root.path(), 2, progress.clone()).expect("scan succeeds");

        assert_eq!(tree.size_bytes, 12_000);
        assert_eq!(tree.file_count, 4);
        assert!(!tree.cancelled);
        assert_eq!(tree.children.len(), 3);
        assert_eq!(tree.children[0].name, "BigFolder");
        assert_eq!(tree.children[0].size_bytes, 10_000);
        assert_eq!(tree.children[1].name, "root.log");
        assert_eq!(tree.children[1].size_bytes, 1_500);
        assert_eq!(tree.children[2].name, "SmallFolder");
        assert_eq!(tree.children[2].size_bytes, 500);

        let pct_sum: f64 = tree.children.iter().map(|c| c.percentage).sum();
        assert!((pct_sum - 100.0).abs() < 0.1);
    }

    #[test]
    fn scanner_respects_cancel_signal() {
        let root = tempdir().expect("create temp dir");
        fs::write(root.path().join("a.bin"), vec![0u8; 1024]).unwrap();

        let progress = ScanProgress::new();
        progress.cancel();

        let tree = scan_directory_tree(root.path(), 2, progress).expect("scan returns");
        assert!(tree.cancelled);
    }

    #[test]
    fn scanner_errors_on_missing_path() {
        let progress = ScanProgress::new();
        let missing = Path::new("Z:\\__disklens_definitely_nonexistent_path_987654__");
        assert!(scan_directory_tree(missing, 2, progress).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn detects_windows_drives() {
        let drives = get_drives_info();
        assert!(!drives.is_empty(), "Expected at least one Windows drive");
        assert!(
            drives.iter().any(|d| d.letter == "C"),
            "Expected C: drive to be detected"
        );
    }
}
