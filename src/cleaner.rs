use crate::scanner::{calculate_folder_stats, format_size, is_reparse_or_symlink_dir};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Hard-coded critical Windows paths (lowercase, normalized without trailing backslash)
/// that must NEVER be deleted under any circumstances.
const CRITICAL_BLACKLIST: &[&str] = &[
    "c:",
    "c:\\windows",
    "c:\\windows\\system32",
    "c:\\windows\\syswow64",
    "c:\\windows\\winsxs",
    "c:\\windows\\boot",
    "c:\\program files",
    "c:\\program files (x86)",
    "c:\\programdata",
    "c:\\users",
    "c:\\pagefile.sys",
    "c:\\hiberfil.sys",
    "c:\\swapfile.sys",
    "c:\\bootmgr",
    "c:\\system volume information",
    "c:\\$recycle.bin",
    "d:",
    "d:\\system volume information",
    "d:\\$recycle.bin",
    "e:",
    "e:\\system volume information",
    "e:\\$recycle.bin",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanDetail {
    pub status: String,
    pub path: String,
    pub bytes_freed: u64,
    pub bytes_freed_formatted: String,
    pub deleted_files: u64,
    pub deleted_folders: u64,
    pub skipped_locked_items: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanResult {
    pub total_bytes_freed: u64,
    pub total_freed_formatted: String,
    pub total_deleted_files: u64,
    pub total_deleted_folders: u64,
    pub total_skipped_locked_files: u64,
    pub used_recycle_bin: bool,
    pub details: Vec<CleanDetail>,
}

/// Lexically normalize a Windows path to lowercase with `\` separators and no trailing backslash,
/// resolving `.` and `..` components so traversal tricks cannot bypass the security barrier.
pub fn normalize_windows_path(raw: &Path) -> String {
    let raw_str = raw.to_string_lossy();
    let trimmed = raw_str.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);

    let unified = stripped.replace('/', "\\");
    let candidate = PathBuf::from(&unified);

    let abs = if candidate.is_absolute() || is_drive_prefixed(&unified) {
        candidate
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(candidate)
    } else {
        candidate
    };

    let mut stack: Vec<String> = Vec::new();
    let mut prefix_part: Option<String> = None;
    let mut has_root = false;

    for comp in abs.components() {
        match comp {
            Component::Prefix(p) => {
                prefix_part = Some(p.as_os_str().to_string_lossy().to_lowercase());
            }
            Component::RootDir => {
                has_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                stack.pop();
            }
            Component::Normal(seg) => {
                stack.push(seg.to_string_lossy().to_lowercase());
            }
        }
    }

    let mut out = String::new();
    if let Some(pref) = prefix_part {
        out.push_str(&pref);
    }
    if has_root && !stack.is_empty() {
        out.push('\\');
    }
    out.push_str(&stack.join("\\"));
    out.trim_end_matches('\\').to_string()
}

fn is_drive_prefixed(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_same_or_under(normalized: &str, base: &str) -> bool {
    normalized == base
        || normalized
            .strip_prefix(base)
            .is_some_and(|rest| rest.starts_with('\\'))
}

/// Strictly verifies that `target_path` does NOT target or live inside a Red-Zone system path.
/// Enforced internally by the cleaner before any deletion attempt.
pub fn is_path_safe_to_delete(target_path: &Path) -> bool {
    let user_home = std::env::var("USERPROFILE").ok();
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    is_path_safe_to_delete_with_env(target_path, user_home.as_deref(), &system_root)
}

pub fn is_path_safe_to_delete_with_env(
    target_path: &Path,
    user_home: Option<&str>,
    system_root: &str,
) -> bool {
    let normalized = normalize_windows_path(target_path);
    if normalized.is_empty() {
        return false;
    }

    // 1. Block any drive root (e.g. "c:", "d:", "z:") or bare UNC share roots.
    if normalized.len() <= 2 && normalized.ends_with(':') {
        return false;
    }
    if normalized.starts_with("\\\\") {
        let parts: Vec<&str> = normalized
            .trim_start_matches('\\')
            .split('\\')
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() <= 2 {
            return false;
        }
    }

    // 2. Direct critical blacklist check.
    if CRITICAL_BLACKLIST.contains(&normalized.as_str()) {
        return false;
    }

    // 3. Generalized system-protected paths on ANY drive letter (<x>:\...).
    if is_drive_prefixed(&normalized) && normalized.len() > 3 {
        let after_drive = &normalized[3..];
        let protected_drive_roots = [
            "system volume information",
            "$recycle.bin",
            "pagefile.sys",
            "hiberfil.sys",
            "swapfile.sys",
            "bootmgr",
            "recovery",
        ];
        for entry in protected_drive_roots {
            if is_same_or_under(after_drive, entry) {
                return false;
            }
        }
    }

    // 4. Protect all of C:\Windows (and %SystemRoot%) EXCEPT explicitly whitelisted cache folders:
    //    <Windows>\Temp and <Windows>\SoftwareDistribution\Download.
    let sys_norm = normalize_windows_path(Path::new(system_root));
    for win_root in ["c:\\windows", sys_norm.as_str()] {
        if !win_root.is_empty() && is_same_or_under(&normalized, win_root) {
            let allowed_temp = format!("{win_root}\\temp");
            let allowed_wu = format!("{win_root}\\softwaredistribution\\download");
            if !is_same_or_under(&normalized, &allowed_temp)
                && !is_same_or_under(&normalized, &allowed_wu)
            {
                return false;
            }
        }
    }

    // 5. Prevent deleting the entire current user profile directory (e.g. C:\Users\<Name>).
    if let Some(home) = user_home {
        let home_norm = normalize_windows_path(Path::new(home));
        if !home_norm.is_empty() && normalized == home_norm {
            return false;
        }
    }

    true
}

fn is_preserved_cache_root(normalized: &str) -> bool {
    normalized.ends_with("\\temp")
        || normalized.ends_with("\\softwaredistribution\\download")
}

/// Empties the Windows Recycle Bin on all drives via Shell32 `SHEmptyRecycleBinW`.
#[cfg(windows)]
pub fn empty_windows_recycle_bin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };

    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // SAFETY: Passing NULL HWND and NULL root path clears Recycle Bin across all drives silently.
    let hr = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) };
    // S_OK (0) = emptied, E_UNEXPECTED (0x8000FFFF as i32) often occurs when Recycle Bin is already empty.
    if hr == 0 || hr == -2147418113 {
        Ok(())
    } else {
        Err(format!("SHEmptyRecycleBinW returned HRESULT 0x{:08X}", hr as u32))
    }
}

#[cfg(not(windows))]
pub fn empty_windows_recycle_bin() -> Result<(), String> {
    Err("Emptying Recycle Bin is only supported on Windows.".to_string())
}

fn remove_single_file(path: &Path, use_recycle_bin: bool) -> Result<(), String> {
    if use_recycle_bin {
        trash::delete(path).map_err(|e| e.to_string())
    } else {
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

fn remove_whole_dir(path: &Path, use_recycle_bin: bool) -> Result<(), String> {
    if use_recycle_bin {
        trash::delete(path).map_err(|e| e.to_string())
    } else {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
}

/// Safely deletes a file or directory, enforcing Red-Zone guards before touching the filesystem.
/// Locked files are skipped gracefully without aborting the cleanup pass.
pub fn delete_target_path(target_path: &Path, use_recycle_bin: bool) -> CleanDetail {
    let display_path = target_path.display().to_string();

    // CRITICAL SAFETY BARRIER: check protection rules BEFORE any filesystem access.
    if !is_path_safe_to_delete(target_path) {
        return CleanDetail {
            status: "blocked".to_string(),
            path: display_path,
            bytes_freed: 0,
            bytes_freed_formatted: format_size(0),
            deleted_files: 0,
            deleted_folders: 0,
            skipped_locked_items: 0,
            errors: vec![
                "Path is protected by system security rules and cannot be deleted.".to_string(),
            ],
        };
    }

    if !target_path.exists() {
        return CleanDetail {
            status: "not_found".to_string(),
            path: display_path,
            bytes_freed: 0,
            bytes_freed_formatted: format_size(0),
            deleted_files: 0,
            deleted_folders: 0,
            skipped_locked_items: 0,
            errors: Vec::new(),
        };
    }

    let Ok(meta) = fs::symlink_metadata(target_path) else {
        return CleanDetail {
            status: "skipped".to_string(),
            path: display_path,
            bytes_freed: 0,
            bytes_freed_formatted: format_size(0),
            deleted_files: 0,
            deleted_folders: 0,
            skipped_locked_items: 1,
            errors: vec!["Could not read path metadata.".to_string()],
        };
    };

    // Never follow or destroy a directory junction/reparse point recursively.
    if is_reparse_or_symlink_dir(&meta) {
        return CleanDetail {
            status: "skipped".to_string(),
            path: display_path,
            bytes_freed: 0,
            bytes_freed_formatted: format_size(0),
            deleted_files: 0,
            deleted_folders: 0,
            skipped_locked_items: 1,
            errors: vec!["Skipped symlink/junction for safety.".to_string()],
        };
    }

    let mut bytes_freed: u64 = 0;
    let mut deleted_files: u64 = 0;
    let mut deleted_folders: u64 = 0;
    let mut skipped_count: u64 = 0;
    let mut errors: Vec<String> = Vec::new();

    if meta.is_file() {
        let initial_size = meta.len();
        match remove_single_file(target_path, use_recycle_bin) {
            Ok(()) => {
                bytes_freed = initial_size;
                deleted_files = 1;
            }
            Err(err) => {
                skipped_count = 1;
                errors.push(format!("File locked or permission denied: {err}"));
            }
        }
    } else if meta.is_dir() {
        let (initial_size, initial_files, initial_folders) =
            calculate_folder_stats(target_path, 10, None);
        let normalized = normalize_windows_path(target_path);
        let preserve_root = is_preserved_cache_root(&normalized);

        let mut deleted_atomically = false;
        if !preserve_root && remove_whole_dir(target_path, use_recycle_bin).is_ok() {
            bytes_freed = initial_size;
            deleted_files = initial_files;
            deleted_folders = initial_folders + 1;
            deleted_atomically = true;
        }

        if !deleted_atomically {
            delete_directory_contents_gracefully(
                target_path,
                use_recycle_bin,
                0,
                &mut bytes_freed,
                &mut deleted_files,
                &mut deleted_folders,
                &mut skipped_count,
                &mut errors,
            );
        }
    }

    let status = if bytes_freed > 0 || deleted_files > 0 || deleted_folders > 0 {
        "success"
    } else if skipped_count > 0 {
        "skipped"
    } else {
        "empty"
    }
    .to_string();

    errors.truncate(5);

    CleanDetail {
        status,
        path: display_path,
        bytes_freed,
        bytes_freed_formatted: format_size(bytes_freed),
        deleted_files,
        deleted_folders,
        skipped_locked_items: skipped_count,
        errors,
    }
}

#[allow(clippy::too_many_arguments)]
fn delete_directory_contents_gracefully(
    dir_path: &Path,
    use_recycle_bin: bool,
    depth: usize,
    bytes_freed: &mut u64,
    deleted_files: &mut u64,
    deleted_folders: &mut u64,
    skipped_count: &mut u64,
    errors: &mut Vec<String>,
) {
    if depth > 12 {
        return;
    }

    let rd = match fs::read_dir(dir_path) {
        Ok(rd) => rd,
        Err(err) => {
            *skipped_count += 1;
            if errors.len() < 5 {
                errors.push(format!("Cannot read {}: {err}", dir_path.display()));
            }
            return;
        }
    };

    for entry_res in rd {
        let Ok(entry) = entry_res else {
            *skipped_count += 1;
            continue;
        };
        let entry_path = entry.path();
        if !is_path_safe_to_delete(&entry_path) {
            *skipped_count += 1;
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&entry_path) else {
            *skipped_count += 1;
            continue;
        };

        if meta.is_file() {
            let sz = meta.len();
            if remove_single_file(&entry_path, use_recycle_bin).is_ok() {
                *bytes_freed = bytes_freed.saturating_add(sz);
                *deleted_files += 1;
            } else {
                *skipped_count += 1;
            }
        } else if meta.is_dir() && !is_reparse_or_symlink_dir(&meta) {
            let (d_size, d_files, d_folders) = calculate_folder_stats(&entry_path, 8, None);
            if remove_whole_dir(&entry_path, use_recycle_bin).is_ok() {
                *bytes_freed = bytes_freed.saturating_add(d_size);
                *deleted_files += d_files;
                *deleted_folders += d_folders + 1;
            } else {
                // One or more files inside this subfolder may be locked; clean unlocked siblings inside.
                delete_directory_contents_gracefully(
                    &entry_path,
                    use_recycle_bin,
                    depth + 1,
                    bytes_freed,
                    deleted_files,
                    deleted_folders,
                    skipped_count,
                    errors,
                );
                // Try removing now-empty directory quietly.
                if fs::remove_dir(&entry_path).is_ok() {
                    *deleted_folders += 1;
                }
            }
        }
    }
}

/// Clean a batch of selected paths and invoke an optional progress callback `(completed, total, current_path)`.
pub fn clean_selected_paths<F>(
    paths: &[PathBuf],
    use_recycle_bin: bool,
    mut on_progress: F,
) -> CleanResult
where
    F: FnMut(usize, usize, &Path),
{
    let total = paths.len();
    let mut total_freed: u64 = 0;
    let mut total_files: u64 = 0;
    let mut total_folders: u64 = 0;
    let mut total_skipped: u64 = 0;
    let mut details = Vec::with_capacity(total);

    for (idx, path) in paths.iter().enumerate() {
        on_progress(idx, total, path);
        let detail = delete_target_path(path, use_recycle_bin);
        total_freed = total_freed.saturating_add(detail.bytes_freed);
        total_files += detail.deleted_files;
        total_folders += detail.deleted_folders;
        total_skipped += detail.skipped_locked_items;
        details.push(detail);
    }

    CleanResult {
        total_bytes_freed: total_freed,
        total_freed_formatted: format_size(total_freed),
        total_deleted_files: total_files,
        total_deleted_folders: total_folders,
        total_skipped_locked_files: total_skipped,
        used_recycle_bin: use_recycle_bin,
        details,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn red_zone_security_barrier_blocks_all_critical_paths() {
        let protected = [
            "C:\\",
            "C:",
            "D:\\",
            "E:\\",
            "C:\\Windows",
            "c:\\windows\\",
            "C:\\Windows\\System32",
            "C:\\Windows\\System32\\ntoskrnl.exe",
            "C:\\Windows\\SysWOW64",
            "C:\\Windows\\WinSxS",
            "C:\\Program Files",
            "C:\\Program Files (x86)",
            "C:\\Users",
            "C:\\pagefile.sys",
            "C:\\hiberfil.sys",
            "C:\\swapfile.sys",
            "D:\\pagefile.sys",
            "C:\\System Volume Information",
            "D:\\System Volume Information",
            "F:\\System Volume Information\\tracking.log",
            "C:\\$Recycle.Bin",
            "D:\\$Recycle.Bin",
            "C:\\Windows\\Temp\\..\\System32",
            "\\\\?\\C:\\Windows\\System32",
            "",
        ];

        for p in protected {
            assert!(
                !is_path_safe_to_delete_with_env(
                    Path::new(p),
                    Some("C:\\Users\\TestUser"),
                    "C:\\Windows"
                ),
                "Expected protected path to be BLOCKED: {p}"
            );
        }

        // User home root must be blocked, while Temp inside it must be allowed.
        assert!(!is_path_safe_to_delete_with_env(
            Path::new("C:\\Users\\TestUser"),
            Some("C:\\Users\\TestUser"),
            "C:\\Windows"
        ));
    }

    #[test]
    fn allows_whitelisted_cache_and_temp_paths() {
        let safe = [
            "C:\\Windows\\Temp",
            "C:\\Windows\\Temp\\stale.tmp",
            "C:\\Windows\\SoftwareDistribution\\Download",
            "C:\\Windows\\SoftwareDistribution\\Download\\update.cab",
            "C:\\Users\\TestUser\\AppData\\Local\\Temp",
            "C:\\Users\\TestUser\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache",
            "D:\\DeliveryOptimization",
        ];

        for p in safe {
            assert!(
                is_path_safe_to_delete_with_env(
                    Path::new(p),
                    Some("C:\\Users\\TestUser"),
                    "C:\\Windows"
                ),
                "Expected cache path to be ALLOWED: {p}"
            );
        }
    }

    #[test]
    fn cleaner_refuses_to_delete_protected_paths_even_programmatically() {
        for p in ["C:\\Windows", "C:\\pagefile.sys", "C:\\hiberfil.sys", "C:\\"] {
            let res = delete_target_path(Path::new(p), false);
            assert_eq!(res.status, "blocked");
            assert_eq!(res.bytes_freed, 0);
            assert!(!res.errors.is_empty());
        }
    }

    #[test]
    fn cleaner_deletes_temporary_files_permanently_and_preserves_temp_root() {
        let sandbox = tempdir().expect("tempdir");
        let temp_root = sandbox.path().join("Temp");
        fs::create_dir_all(temp_root.join("sub")).unwrap();
        fs::write(temp_root.join("a.tmp"), vec![7u8; 4096]).unwrap();
        fs::write(temp_root.join("sub").join("b.tmp"), vec![8u8; 2048]).unwrap();

        let res = delete_target_path(&temp_root, false);
        assert_eq!(res.status, "success");
        assert_eq!(res.bytes_freed, 6144);
        assert!(temp_root.exists(), "Temp parent folder must be preserved");
        assert_eq!(fs::read_dir(&temp_root).unwrap().count(), 0);
    }

    #[test]
    fn cleaner_deletes_regular_cache_folder_atomically() {
        let sandbox = tempdir().expect("tempdir");
        let cache_dir = sandbox.path().join("GPUCache");
        fs::create_dir_all(&cache_dir).unwrap();
        fs::write(cache_dir.join("shader.bin"), vec![9u8; 5000]).unwrap();

        let res = clean_selected_paths(std::slice::from_ref(&cache_dir), false, |_, _, _| {});
        assert_eq!(res.total_bytes_freed, 5000);
        assert!(!cache_dir.exists());
    }
}
