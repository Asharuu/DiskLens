use crate::advisor::{AdvisorEnv, get_smart_recommendations_with_env};
use crate::cleaner::{clean_selected_paths, delete_target_path, is_path_safe_to_delete};
use crate::explainer::{SafetyZone, analyze_directory_purpose};
use crate::history::{HistorySummary, load_history_from, record_cleanup_session_to};
use crate::scanner::{ScanProgress, get_drives_info, scan_directory_tree};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

/// Direct Rust port of the original `backend/test_suite.py` checks plus end-to-end safety checks.
#[test]
fn ported_python_test_suite_parity() {
    // 1. Drive detection
    #[cfg(windows)]
    {
        let drives = get_drives_info();
        assert!(!drives.is_empty(), "Expected at least one connected Windows drive");
        assert!(drives.iter().any(|d| d.letter == "C"));
    }

    // 2. Red-Zone security protection barrier
    assert!(
        !is_path_safe_to_delete(Path::new("C:\\Windows")),
        "System Windows must be protected!"
    );
    assert!(
        !is_path_safe_to_delete(Path::new("C:\\pagefile.sys")),
        "pagefile.sys must be protected!"
    );
    assert!(
        !is_path_safe_to_delete(Path::new("C:\\hiberfil.sys")),
        "hiberfil.sys must be protected!"
    );
    assert!(
        !is_path_safe_to_delete(Path::new("C:\\")),
        "Root drive must be protected!"
    );

    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        let user_temp = Path::new(&local_appdata).join("Temp");
        assert!(
            is_path_safe_to_delete(&user_temp),
            "User Temp should be deletable"
        );
    }

    // 3. Directory Explainer Intelligence lookups (exact sample suite from test_suite.py)
    let sample_tests = [
        (
            "C:\\Users\\TestUser\\AppData\\Local\\AMD\\DxCache",
            SafetyZone::Safe,
        ),
        (
            "C:\\Users\\TestUser\\AppData\\Local\\D3DSCache",
            SafetyZone::Safe,
        ),
        ("C:\\Windows", SafetyZone::Protected),
        ("D:\\Capcut", SafetyZone::Review),
        (
            "C:\\Users\\TestUser\\AppData\\Local\\Temp",
            SafetyZone::Safe,
        ),
    ];

    for (path, expected_zone) in sample_tests {
        let exp = analyze_directory_purpose(Path::new(path));
        assert!(!exp.title.is_empty());
        assert!(!exp.if_deleted.is_empty());
        assert_eq!(exp.category, expected_zone, "Mismatch for {path}");
    }
}

/// End-to-end integration: Advisor classifies -> Cleaner cleans Green Zone while blocking Red Zone -> History records.
#[test]
fn end_to_end_advisor_cleaner_and_history_pipeline() {
    let sandbox = tempdir().expect("create sandbox");
    let home = sandbox.path().join("Home");
    let local = home.join("AppData").join("Local");
    let temp_dir = local.join("Temp");
    let npm_cache = local.join("npm-cache");

    fs::create_dir_all(&temp_dir).unwrap();
    fs::create_dir_all(&npm_cache).unwrap();
    fs::write(temp_dir.join("stale_1.tmp"), vec![42u8; 3_000]).unwrap();
    fs::write(npm_cache.join("pkg.tgz"), vec![99u8; 7_000]).unwrap();

    // 1. Scan sandbox tree
    let tree = scan_directory_tree(sandbox.path(), 3, ScanProgress::new()).expect("tree scan");
    assert_eq!(tree.size_bytes, 10_000);

    // 2. Advisor classifies caches into Safe Zone and core OS items into Protected Zone
    let env = AdvisorEnv {
        user_home: home,
        local_appdata: local,
        temp_dir: temp_dir.clone(),
        system_root: sandbox.path().join("FakeSys"),
        delivery_roots: Vec::new(),
        capcut_extra_roots: Vec::new(),
        extra_downloads_dirs: Vec::new(),
        protected_root_drive: "C".to_string(),
        min_threshold_override: Some(100),
    };
    let advisor = get_smart_recommendations_with_env(&env);
    assert_eq!(advisor.safe.len(), 2);
    assert_eq!(advisor.protected.len(), 4);

    // 3. Attempt cleaning Safe Zone paths PLUS an injected Red-Zone path (`C:\Windows`)
    let mut paths_to_clean: Vec<_> = advisor
        .safe
        .iter()
        .flat_map(|item| item.paths.iter().cloned())
        .collect();
    paths_to_clean.push(Path::new("C:\\Windows").to_path_buf());

    let result = clean_selected_paths(&paths_to_clean, false, |_, _, _| {});
    assert_eq!(result.total_bytes_freed, 10_000);
    assert!(
        result
            .details
            .iter()
            .any(|d| d.path == "C:\\Windows" && d.status == "blocked"),
        "C:\\Windows must always be blocked inside cleaner"
    );
    assert!(temp_dir.exists(), "Temp folder itself stays intact");
    assert!(!npm_cache.exists(), "npm-cache directory removed cleanly");

    // 4. Persist session into cleanup_history.json and verify totals
    let history_file = sandbox.path().join("cleanup_history.json");
    record_cleanup_session_to(
        &history_file,
        result.total_bytes_freed,
        &result.total_freed_formatted,
        result.total_deleted_files,
        result.total_deleted_folders,
        result.total_skipped_locked_files,
        result.used_recycle_bin,
        &result.details,
    )
    .expect("write history");

    let loaded = load_history_from(&history_file);
    let summary = HistorySummary::from_entries(loaded);
    assert_eq!(summary.total_sessions, 1);
    assert_eq!(summary.total_all_time_bytes, 10_000);
}

#[test]
fn blocked_direct_delete_never_touches_disk_for_system_files() {
    let detail = delete_target_path(Path::new("C:\\Windows\\System32\\cmd.exe"), true);
    assert_eq!(detail.status, "blocked");
    assert_eq!(detail.bytes_freed, 0);
}

#[test]
fn real_cleanup_history_file_parses_without_data_loss() {
    let manifest_history = Path::new(env!("CARGO_MANIFEST_DIR")).join("cleanup_history.json");
    if manifest_history.exists() {
        let entries = load_history_from(&manifest_history);
        assert!(
            !entries.is_empty(),
            "Existing cleanup_history.json should parse into non-empty sessions"
        );
        let summary = HistorySummary::from_entries(entries);
        assert!(summary.total_all_time_bytes > 0);
    }
}
