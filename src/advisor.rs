use crate::explainer::SafetyZone;
use crate::scanner::{calculate_folder_size_fast, format_size};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecommendationItem {
    pub id: String,
    pub title: String,
    pub app: String,
    pub category: SafetyZone,
    pub safety_score: u8,
    pub description: String,
    pub impact: String,
    pub paths: Vec<PathBuf>,
    pub total_bytes: u64,
    pub total_formatted: String,
    pub default_checked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdvisorSummary {
    pub total_safe_bytes: u64,
    pub total_safe_formatted: String,
    pub total_review_bytes: u64,
    pub total_review_formatted: String,
    pub total_reclaimable_bytes: u64,
    pub total_reclaimable_formatted: String,
    pub safe_items_count: usize,
    pub review_items_count: usize,
    pub protected_items_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdvisorData {
    pub summary: AdvisorSummary,
    pub safe: Vec<RecommendationItem>,
    pub review: Vec<RecommendationItem>,
    pub protected: Vec<RecommendationItem>,
}

/// Environment roots used by the Smart Advisor rules engine.
/// Separating paths into a struct allows deterministic, isolated unit testing.
#[derive(Debug, Clone)]
pub struct AdvisorEnv {
    pub user_home: PathBuf,
    pub local_appdata: PathBuf,
    pub temp_dir: PathBuf,
    pub system_root: PathBuf,
    pub delivery_roots: Vec<PathBuf>,
    pub capcut_extra_roots: Vec<PathBuf>,
    pub extra_downloads_dirs: Vec<PathBuf>,
    pub protected_root_drive: String,
    /// Optional byte threshold override (used by unit tests with tiny synthetic files).
    pub min_threshold_override: Option<u64>,
}

impl AdvisorEnv {
    pub fn from_system(drive_letter: &str) -> Self {
        let user_home = std::env::var("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\Users\\Default"));
        let local_appdata = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| user_home.join("AppData").join("Local"));
        let temp_dir = std::env::var("TEMP")
            .map(PathBuf::from)
            .unwrap_or_else(|_| local_appdata.join("Temp"));
        let system_root = std::env::var("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\Windows"));

        let mut extra_downloads = vec![user_home.join("Downloads")];
        let secondary_dl = PathBuf::from("D:\\Hype 5 AMD\\Downloads");
        if secondary_dl.exists() && secondary_dl != extra_downloads[0] {
            extra_downloads.push(secondary_dl);
        }

        Self {
            user_home,
            local_appdata,
            temp_dir,
            system_root,
            delivery_roots: vec![
                PathBuf::from("D:\\DeliveryOptimization"),
                PathBuf::from("C:\\DeliveryOptimization"),
            ],
            capcut_extra_roots: vec![
                PathBuf::from("D:\\Capcut\\Cache"),
                PathBuf::from("D:\\Capcut\\temp"),
            ],
            extra_downloads_dirs: extra_downloads,
            protected_root_drive: drive_letter.to_uppercase(),
            min_threshold_override: None,
        }
    }

    fn threshold(&self, default_bytes: u64) -> u64 {
        self.min_threshold_override.unwrap_or(default_bytes)
    }
}

fn collect_browser_cache_dirs(user_data_dir: &Path, sub_names: &[&str]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if !user_data_dir.exists() {
        return dirs;
    }

    let mut profile_dirs = Vec::new();
    let default_profile = user_data_dir.join("Default");
    if default_profile.is_dir() {
        profile_dirs.push(default_profile);
    }

    if let Ok(rd) = fs::read_dir(user_data_dir) {
        for entry in rd.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("Profile ") && entry.path().is_dir() {
                profile_dirs.push(entry.path());
            }
        }
    }

    for profile in profile_dirs {
        for sub in sub_names {
            let candidate = profile.join(sub);
            if candidate.exists() {
                dirs.push(candidate);
            }
        }
    }

    dirs
}

fn collect_corrupted_profiles(user_data_dir: &Path) -> Vec<PathBuf> {
    let mut matches = Vec::new();
    let Ok(rd) = fs::read_dir(user_data_dir) else {
        return matches;
    };
    for entry in rd.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".old") || name.contains(".corrupted") {
            matches.push(entry.path());
        }
    }
    matches
}

fn sum_paths_parallel(paths: &[PathBuf], max_depth: usize) -> u64 {
    paths
        .par_iter()
        .map(|p| calculate_folder_size_fast(p, max_depth))
        .sum()
}

fn is_installer_archive_name(file_name_lower: &str) -> bool {
    const EXTS: &[&str] = &[".exe", ".msi", ".iso", ".zip", ".rar", ".7z", ".tar.gz"];
    EXTS.iter().any(|ext| file_name_lower.ends_with(ext))
}

/// Analyze system caches, reviewable leftovers, and Red-Zone protected files using real OS paths.
pub fn get_smart_recommendations(drive_letter: &str) -> AdvisorData {
    let env = AdvisorEnv::from_system(drive_letter);
    get_smart_recommendations_with_env(&env)
}

/// Core 3-zone recommendation classifier powered by `AdvisorEnv`.
pub fn get_smart_recommendations_with_env(env: &AdvisorEnv) -> AdvisorData {
    let mut safe = Vec::new();
    let mut review = Vec::new();
    let mut protected = Vec::new();

    const MB: u64 = 1024 * 1024;

    // =========================================================================
    // 1. GREEN ZONE: Safe to Delete (100% safe regenerable caches & temp files)
    // =========================================================================

    // A. Windows & User Temp
    let mut temp_paths = Vec::new();
    if env.temp_dir.exists() {
        temp_paths.push(env.temp_dir.clone());
    }
    let win_temp = env.system_root.join("Temp");
    if win_temp.exists() && !temp_paths.contains(&win_temp) {
        temp_paths.push(win_temp);
    }
    let temp_size = sum_paths_parallel(&temp_paths, 4);
    if temp_size > env.threshold(10 * MB) {
        safe.push(RecommendationItem {
            id: "win_temp_files".to_string(),
            title: "Temporary Windows & User Files (%TEMP%)".to_string(),
            app: "Windows System".to_string(),
            category: SafetyZone::Safe,
            safety_score: 100,
            description: "Temporary working files left behind by installers and apps. Safe to remove to recover space immediately.".to_string(),
            impact: "No impact on personal files or installed applications. Locked files are skipped safely.".to_string(),
            paths: temp_paths,
            total_bytes: temp_size,
            total_formatted: format_size(temp_size),
            default_checked: true,
        });
    }

    // B. Google Chrome Caches
    let chrome_user_data = env
        .local_appdata
        .join("Google")
        .join("Chrome")
        .join("User Data");
    let chrome_cache_dirs = collect_browser_cache_dirs(
        &chrome_user_data,
        &["Cache", "Code Cache", "GPUCache", "Media Cache"],
    );
    let chrome_cache_size = sum_paths_parallel(&chrome_cache_dirs, 3);
    if chrome_cache_size > env.threshold(20 * MB) {
        safe.push(RecommendationItem {
            id: "chrome_browser_cache".to_string(),
            title: "Google Chrome Web & Media Cache".to_string(),
            app: "Google Chrome".to_string(),
            category: SafetyZone::Safe,
            safety_score: 98,
            description: "Cached website images, scripts, and media files. Does NOT delete bookmarks, logins, or saved passwords.".to_string(),
            impact: "Websites may take a fraction of a second longer to reload assets on first visit.".to_string(),
            paths: chrome_cache_dirs,
            total_bytes: chrome_cache_size,
            total_formatted: format_size(chrome_cache_size),
            default_checked: true,
        });
    }

    // C. Microsoft Edge Caches
    let edge_user_data = env
        .local_appdata
        .join("Microsoft")
        .join("Edge")
        .join("User Data");
    let edge_cache_dirs =
        collect_browser_cache_dirs(&edge_user_data, &["Cache", "Code Cache", "GPUCache"]);
    let edge_cache_size = sum_paths_parallel(&edge_cache_dirs, 3);
    if edge_cache_size > env.threshold(20 * MB) {
        safe.push(RecommendationItem {
            id: "edge_browser_cache".to_string(),
            title: "Microsoft Edge Web Cache".to_string(),
            app: "Microsoft Edge".to_string(),
            category: SafetyZone::Safe,
            safety_score: 98,
            description: "Temporary browsing cache for Microsoft Edge. Bookmarks, history, and signed-in accounts stay intact.".to_string(),
            impact: "Safe. Websites re-fetch fresh static assets automatically.".to_string(),
            paths: edge_cache_dirs,
            total_bytes: edge_cache_size,
            total_formatted: format_size(edge_cache_size),
            default_checked: true,
        });
    }

    // D. Brave Browser Caches
    let brave_user_data = env
        .local_appdata
        .join("BraveSoftware")
        .join("Brave-Browser")
        .join("User Data");
    let brave_cache_dirs =
        collect_browser_cache_dirs(&brave_user_data, &["Cache", "Code Cache", "GPUCache"]);
    let brave_cache_size = sum_paths_parallel(&brave_cache_dirs, 3);
    if brave_cache_size > env.threshold(20 * MB) {
        safe.push(RecommendationItem {
            id: "brave_browser_cache".to_string(),
            title: "Brave Browser Web Cache".to_string(),
            app: "Brave Browser".to_string(),
            category: SafetyZone::Safe,
            safety_score: 98,
            description: "Cached web resources for Brave Browser. Does not remove bookmarks, rewards, or passwords.".to_string(),
            impact: "Safe. Assets are rebuilt automatically during normal browsing.".to_string(),
            paths: brave_cache_dirs,
            total_bytes: brave_cache_size,
            total_formatted: format_size(brave_cache_size),
            default_checked: true,
        });
    }

    // E. Developer Package Caches (NPM & Pip)
    let mut dev_cache_paths = Vec::new();
    let npm_local = env.local_appdata.join("npm-cache");
    if npm_local.exists() {
        dev_cache_paths.push(npm_local);
    } else {
        let npm_home = env.user_home.join(".npm").join("_cacache");
        if npm_home.exists() {
            dev_cache_paths.push(npm_home);
        }
    }
    let pip_cache = env.local_appdata.join("pip").join("cache");
    if pip_cache.exists() {
        dev_cache_paths.push(pip_cache);
    }
    let dev_cache_size = sum_paths_parallel(&dev_cache_paths, 4);
    if dev_cache_size > env.threshold(50 * MB) {
        safe.push(RecommendationItem {
            id: "dev_package_cache".to_string(),
            title: "Node.js (NPM) & Python (Pip) Package Cache".to_string(),
            app: "Dev Tools (NPM / Pip)".to_string(),
            category: SafetyZone::Safe,
            safety_score: 95,
            description: "Downloaded archive copies of npm and pip packages. Never touches project node_modules or virtualenvs.".to_string(),
            impact: "Future package installs download directly from online registries.".to_string(),
            paths: dev_cache_paths,
            total_bytes: dev_cache_size,
            total_formatted: format_size(dev_cache_size),
            default_checked: true,
        });
    }

    // F. Delivery Optimization & Windows Update Download Cache
    let mut delivery_paths = env.delivery_roots.clone();
    delivery_paths.push(
        env.system_root
            .join("SoftwareDistribution")
            .join("Download"),
    );
    let existing_delivery: Vec<PathBuf> = delivery_paths
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    let delivery_size = sum_paths_parallel(&existing_delivery, 3);
    if delivery_size > env.threshold(100 * MB) {
        safe.push(RecommendationItem {
            id: "delivery_opt_cache".to_string(),
            title: "Windows Update & Delivery Optimization Cache".to_string(),
            app: "Windows Update".to_string(),
            category: SafetyZone::Safe,
            safety_score: 95,
            description: "Leftover Windows Update installer packages and LAN peer-sharing cache.".to_string(),
            impact: "Safe. Windows Update continues to operate normally.".to_string(),
            paths: existing_delivery,
            total_bytes: delivery_size,
            total_formatted: format_size(delivery_size),
            default_checked: true,
        });
    }

    // G. GPU Shader Caches (AMD / DirectX / NVIDIA)
    let shader_candidates = [
        env.local_appdata.join("AMD").join("DxCache"),
        env.local_appdata.join("AMD").join("D3DSCache"),
        env.local_appdata.join("D3DSCache"),
        env.local_appdata.join("NVIDIA").join("DXCache"),
        env.local_appdata.join("NVIDIA").join("GLCache"),
    ];
    let existing_shaders: Vec<PathBuf> = shader_candidates
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    let shader_size = sum_paths_parallel(&existing_shaders, 2);
    if shader_size > env.threshold(50 * MB) {
        safe.push(RecommendationItem {
            id: "gpu_shader_cache".to_string(),
            title: "GPU DirectX / AMD / NVIDIA Shader Cache".to_string(),
            app: "Graphics Driver".to_string(),
            category: SafetyZone::Safe,
            safety_score: 96,
            description: "Pre-compiled GPU graphics shaders from apps and games. Drivers regenerate them automatically.".to_string(),
            impact: "Games may recompile shaders briefly on first launch after cleanup.".to_string(),
            paths: existing_shaders,
            total_bytes: shader_size,
            total_formatted: format_size(shader_size),
            default_checked: true,
        });
    }

    // =========================================================================
    // 2. YELLOW ZONE: Review Needed (Safe with minor side effects)
    // =========================================================================

    // A. Chrome Corrupted & Old Backup Profiles
    let corrupted_profiles = collect_corrupted_profiles(&chrome_user_data);
    let corrupted_size = sum_paths_parallel(&corrupted_profiles, 4);
    if corrupted_size > env.threshold(50 * MB) {
        review.push(RecommendationItem {
            id: "chrome_corrupted_profiles".to_string(),
            title: "Chrome Corrupted & Backup Old Profiles (.corrupted / .old)".to_string(),
            app: "Google Chrome".to_string(),
            category: SafetyZone::Review,
            safety_score: 85,
            description: "Old or corrupted Chrome profile backup folders no longer used by your active browser profile.".to_string(),
            impact: "Safe to remove once you verify your current Chrome profile works normally.".to_string(),
            paths: corrupted_profiles,
            total_bytes: corrupted_size,
            total_formatted: format_size(corrupted_size),
            default_checked: false,
        });
    }

    // B. CapCut Video Render & Proxy Cache
    let mut capcut_candidates = vec![
        env.local_appdata
            .join("CapCut")
            .join("User Data")
            .join("Cache"),
        env.local_appdata
            .join("CapCut")
            .join("User Data")
            .join("temp"),
    ];
    capcut_candidates.extend(env.capcut_extra_roots.clone());
    let existing_capcut: Vec<PathBuf> = capcut_candidates
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    let capcut_size = sum_paths_parallel(&existing_capcut, 3);
    if capcut_size > env.threshold(100 * MB) {
        review.push(RecommendationItem {
            id: "capcut_render_cache".to_string(),
            title: "CapCut Video Editing Render & Proxy Cache".to_string(),
            app: "CapCut Video Editor".to_string(),
            category: SafetyZone::Review,
            safety_score: 88,
            description: "Preview render cache and proxy files generated by CapCut. Does NOT remove source videos or project drafts.".to_string(),
            impact: "CapCut will regenerate preview proxies if you reopen older projects.".to_string(),
            paths: existing_capcut,
            total_bytes: capcut_size,
            total_formatted: format_size(capcut_size),
            default_checked: false,
        });
    }

    // C. Spotify Offline Music & Stream Cache
    let spotify_candidates = [
        env.local_appdata.join("Spotify").join("Storage"),
        env.local_appdata.join("Spotify").join("Data"),
        env.local_appdata
            .join("Packages")
            .join("SpotifyAB.SpotifyMusic_zpdnekdrzrea0")
            .join("LocalState")
            .join("Spotify")
            .join("Storage"),
    ];
    let existing_spotify: Vec<PathBuf> = spotify_candidates
        .into_iter()
        .filter(|p| p.exists())
        .collect();
    let spotify_size = sum_paths_parallel(&existing_spotify, 3);
    if spotify_size > env.threshold(100 * MB) {
        review.push(RecommendationItem {
            id: "spotify_offline_cache".to_string(),
            title: "Spotify Offline Music & Stream Cache".to_string(),
            app: "Spotify".to_string(),
            category: SafetyZone::Review,
            safety_score: 90,
            description: "Cached audio tracks streamed or downloaded for offline playback in Spotify.".to_string(),
            impact: "Playlists stay in your account, but offline tracks will need to be re-downloaded.".to_string(),
            paths: existing_spotify,
            total_bytes: spotify_size,
            total_formatted: format_size(spotify_size),
            default_checked: false,
        });
    }

    // D. Old Download Installers & Archives (> 30 days)
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(30 * 24 * 60 * 60))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut old_download_files = Vec::new();
    let mut old_download_size: u64 = 0;
    let mut seen_dl = HashSet::new();

    for dl_dir in &env.extra_downloads_dirs {
        let key = dl_dir.to_string_lossy().to_lowercase();
        if !seen_dl.insert(key) || !dl_dir.exists() {
            continue;
        }
        if let Ok(rd) = fs::read_dir(dl_dir) {
            for entry in rd.filter_map(Result::ok) {
                let path = entry.path();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if !meta.is_file() {
                    continue;
                }
                let name_lower = entry.file_name().to_string_lossy().to_lowercase();
                if is_installer_archive_name(&name_lower)
                    && let Ok(mtime) = meta.modified()
                    && mtime < cutoff
                {
                    old_download_size = old_download_size.saturating_add(meta.len());
                    old_download_files.push(path);
                }
            }
        }
    }

    if old_download_size > env.threshold(100 * MB) {
        review.push(RecommendationItem {
            id: "old_downloads_installers".to_string(),
            title: "Old Installers & Archives in Downloads (> 30 Days)".to_string(),
            app: "Downloads".to_string(),
            category: SafetyZone::Review,
            safety_score: 75,
            description: format!(
                "Found {} installer (.exe/.msi) or archive (.zip/.rar/.7z/.iso) files untouched for over 30 days.",
                old_download_files.len()
            ),
            impact: "Verify these installers are no longer needed before deleting.".to_string(),
            paths: old_download_files,
            total_bytes: old_download_size,
            total_formatted: format_size(old_download_size),
            default_checked: false,
        });
    }

    // =========================================================================
    // 3. RED ZONE: System Protected (Always locked, never deletable)
    // =========================================================================
    let protected_specs: Vec<(&str, PathBuf, &str)> = vec![
        (
            "C:\\Windows (System OS)",
            env.system_root.clone(),
            "Core Windows OS kernel, drivers, DLL libraries, and services. Deleting breaks Windows.",
        ),
        (
            "pagefile.sys (Virtual Memory)",
            PathBuf::from("C:\\pagefile.sys"),
            "Windows dynamic virtual RAM swap file managed directly by the OS kernel.",
        ),
        (
            "hiberfil.sys (Fast Startup / Hibernate)",
            PathBuf::from("C:\\hiberfil.sys"),
            "System memory snapshot for Fast Startup and Hibernation. Use 'powercfg -h off' instead of manual deletion.",
        ),
        (
            "System Volume Information",
            PathBuf::from(format!("{}:\\System Volume Information", if env.protected_root_drive.is_empty() { "C" } else { &env.protected_root_drive })),
            "Partition metadata, NTFS indexing database, and Windows System Restore points.",
        ),
    ];

    for (title, path, reason) in protected_specs {
        let size = if path.exists() {
            if path.is_file() {
                fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
            } else {
                calculate_folder_size_fast(&path, 1)
            }
        } else {
            0
        };

        protected.push(RecommendationItem {
            id: format!("protected_{title}"),
            title: title.to_string(),
            app: "Windows Core Protection".to_string(),
            category: SafetyZone::Protected,
            safety_score: 0,
            description: reason.to_string(),
            impact: "LOCKED: Protected automatically by DiskLens hard-coded security rules.".to_string(),
            paths: vec![path],
            total_bytes: size,
            total_formatted: if size > 0 {
                format_size(size)
            } else {
                "System Locked".to_string()
            },
            default_checked: false,
        });
    }

    // Sort actionable items largest-first inside each zone.
    safe.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    review.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));

    let total_safe_bytes: u64 = safe.iter().map(|i| i.total_bytes).sum();
    let total_review_bytes: u64 = review.iter().map(|i| i.total_bytes).sum();
    let total_reclaimable_bytes = total_safe_bytes.saturating_add(total_review_bytes);

    let summary = AdvisorSummary {
        total_safe_bytes,
        total_safe_formatted: format_size(total_safe_bytes),
        total_review_bytes,
        total_review_formatted: format_size(total_review_bytes),
        total_reclaimable_bytes,
        total_reclaimable_formatted: format_size(total_reclaimable_bytes),
        safe_items_count: safe.len(),
        review_items_count: review.len(),
        protected_items_count: protected.len(),
    };

    AdvisorData {
        summary,
        safe,
        review,
        protected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn advisor_classifies_safe_review_and_protected_zones() {
        let root = tempdir().expect("tempdir");
        let home = root.path().join("User");
        let local = home.join("AppData").join("Local");
        let temp = local.join("Temp");
        let chrome_cache = local
            .join("Google")
            .join("Chrome")
            .join("User Data")
            .join("Default")
            .join("Cache");
        let chrome_corrupted = local
            .join("Google")
            .join("Chrome")
            .join("User Data")
            .join("Profile 1.corrupted_2026");
        let spotify = local.join("Spotify").join("Storage");

        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(&chrome_cache).unwrap();
        fs::create_dir_all(&chrome_corrupted).unwrap();
        fs::create_dir_all(&spotify).unwrap();

        fs::write(temp.join("junk.tmp"), vec![1u8; 4096]).unwrap();
        fs::write(chrome_cache.join("f_0001"), vec![2u8; 8192]).unwrap();
        fs::write(chrome_corrupted.join("History"), vec![3u8; 6000]).unwrap();
        fs::write(spotify.join("track.dat"), vec![4u8; 5000]).unwrap();

        let env = AdvisorEnv {
            user_home: home.clone(),
            local_appdata: local,
            temp_dir: temp,
            system_root: root.path().join("FakeWindows"),
            delivery_roots: Vec::new(),
            capcut_extra_roots: Vec::new(),
            extra_downloads_dirs: vec![home.join("Downloads")],
            protected_root_drive: "C".to_string(),
            min_threshold_override: Some(100),
        };

        let data = get_smart_recommendations_with_env(&env);

        assert!(data.safe.iter().any(|i| i.id == "win_temp_files"));
        assert!(data.safe.iter().any(|i| i.id == "chrome_browser_cache"));
        assert!(data.safe.iter().all(|i| i.default_checked));

        assert!(data.review.iter().any(|i| i.id == "chrome_corrupted_profiles"));
        assert!(data.review.iter().any(|i| i.id == "spotify_offline_cache"));
        assert!(data.review.iter().all(|i| !i.default_checked));

        assert_eq!(data.protected.len(), 4);
        assert!(data
            .protected
            .iter()
            .all(|i| i.category == SafetyZone::Protected && !i.default_checked && i.safety_score == 0));

        assert_eq!(data.summary.total_safe_bytes, 4096 + 8192);
        assert_eq!(data.summary.total_review_bytes, 6000 + 5000);
        assert_eq!(
            data.summary.total_reclaimable_bytes,
            data.summary.total_safe_bytes + data.summary.total_review_bytes
        );
    }
}
