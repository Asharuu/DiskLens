use crate::advisor::{AdvisorData, get_smart_recommendations};
use crate::cleaner::{CleanResult, clean_selected_paths, empty_windows_recycle_bin};
use crate::explainer::{SafetyZone, analyze_directory_purpose};
use crate::history::{
    HistorySummary, clear_history_at, default_history_path, load_history_from,
    record_cleanup_session_to,
};
use crate::scanner::{
    DriveInfo, FileNode, ScanProgress, get_drives_info, open_in_explorer, scan_directory_tree,
};
use crate::ui::modals::{CleanModalState, CleanTargetItem, ExplainerModalState};
use crate::ui::{self, ActiveTab, BG_CANVAS, UiAction};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

enum WorkerEvent {
    AdvisorFinished {
        gen_id: u64,
        data: AdvisorData,
    },
    TreeScanFinished {
        scan_id: u64,
        result: Result<FileNode, String>,
    },
    CleanProgress {
        done: usize,
        total: usize,
        current_path: String,
    },
    CleanFinished {
        result: CleanResult,
        history_error: Option<String>,
    },
    RecycleBinEmptied(Result<(), String>),
}

#[derive(Debug, Clone)]
struct StatusBanner {
    text: String,
    is_error: bool,
}

pub struct DiskLensApp {
    drives: Vec<DriveInfo>,
    selected_drive: String,
    active_tab: ActiveTab,

    // Smart Advisor state
    advisor_data: Option<AdvisorData>,
    is_loading_advisor: bool,
    advisor_gen_id: u64,
    active_zone: SafetyZone,
    selected_advisor_ids: HashSet<String>,
    expanded_advisor_paths: HashSet<String>,

    // Disk Explorer state
    current_scan_path: PathBuf,
    tree_data: Option<FileNode>,
    scan_error: Option<String>,
    is_scanning_tree: bool,
    scan_gen_id: u64,
    scan_progress: Option<Arc<ScanProgress>>,
    search_query: String,

    // Cleanup History state
    history_path: PathBuf,
    history: HistorySummary,
    expanded_history_sessions: HashSet<String>,
    confirm_clear_history: bool,

    // Modals & Utilities
    clean_modal: Option<CleanModalState>,
    explainer_modal: ExplainerModalState,
    is_emptying_bin: bool,
    banner: Option<StatusBanner>,

    // Background worker messaging
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl DiskLensApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::configure_visuals(&cc.egui_ctx);

        let (tx, rx) = mpsc::channel();
        let drives = get_drives_info();
        let selected_drive = drives
            .iter()
            .find(|d| d.letter == "C")
            .or_else(|| drives.first())
            .map(|d| d.letter.clone())
            .unwrap_or_else(|| "C".to_string());

        let current_scan_path = PathBuf::from(format!("{selected_drive}:\\"));
        let history_path = default_history_path();
        let history = HistorySummary::from_entries(load_history_from(&history_path));

        let mut app = Self {
            drives,
            selected_drive: selected_drive.clone(),
            active_tab: ActiveTab::Advisor,
            advisor_data: None,
            is_loading_advisor: false,
            advisor_gen_id: 0,
            active_zone: SafetyZone::Safe,
            selected_advisor_ids: HashSet::new(),
            expanded_advisor_paths: HashSet::new(),
            current_scan_path: current_scan_path.clone(),
            tree_data: None,
            scan_error: None,
            is_scanning_tree: false,
            scan_gen_id: 0,
            scan_progress: None,
            search_query: String::new(),
            history_path,
            history,
            expanded_history_sessions: HashSet::new(),
            confirm_clear_history: false,
            clean_modal: None,
            explainer_modal: ExplainerModalState::default(),
            is_emptying_bin: false,
            banner: None,
            tx,
            rx,
        };

        // Kick off initial background scans so the window opens immediately without blocking.
        app.start_advisor_scan(&selected_drive);
        app.start_tree_scan(current_scan_path);
        app
    }

    fn reload_drives(&mut self) {
        self.drives = get_drives_info();
        if !self.drives.is_empty() && !self.drives.iter().any(|d| d.letter == self.selected_drive) {
            self.selected_drive = self.drives[0].letter.clone();
        }
    }

    fn reload_history(&mut self) {
        self.history = HistorySummary::from_entries(load_history_from(&self.history_path));
    }

    fn start_advisor_scan(&mut self, drive_letter: &str) {
        self.advisor_gen_id = self.advisor_gen_id.wrapping_add(1);
        let gen_id = self.advisor_gen_id;
        self.is_loading_advisor = true;

        let tx = self.tx.clone();
        let drive = drive_letter.to_string();
        thread::spawn(move || {
            let data = get_smart_recommendations(&drive);
            let _ = tx.send(WorkerEvent::AdvisorFinished { gen_id, data });
        });
    }

    fn start_tree_scan(&mut self, target_path: PathBuf) {
        if let Some(prev) = self.scan_progress.take() {
            prev.cancel();
        }

        self.scan_gen_id = self.scan_gen_id.wrapping_add(1);
        let scan_id = self.scan_gen_id;
        self.current_scan_path = target_path.clone();
        self.is_scanning_tree = true;
        self.scan_error = None;
        self.search_query.clear();

        let progress = ScanProgress::new();
        self.scan_progress = Some(Arc::clone(&progress));

        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = scan_directory_tree(&target_path, 2, progress);
            let _ = tx.send(WorkerEvent::TreeScanFinished { scan_id, result });
        });
    }

    fn cancel_active_scan(&mut self) {
        if let Some(progress) = &self.scan_progress {
            progress.cancel();
            self.banner = Some(StatusBanner {
                text: "Cancelling directory scan...".to_string(),
                is_error: false,
            });
        }
    }

    fn start_clean_job(&mut self, paths: Vec<PathBuf>, use_recycle_bin: bool) {
        let total = paths.len();
        if let Some(modal) = &mut self.clean_modal {
            modal.is_cleaning = true;
            modal.progress_done = 0;
            modal.progress_total = total;
            modal.progress_current = paths
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
        }

        let tx = self.tx.clone();
        let history_path = self.history_path.clone();
        thread::spawn(move || {
            let tx_prog = tx.clone();
            let result = clean_selected_paths(&paths, use_recycle_bin, |done, total, current| {
                let _ = tx_prog.send(WorkerEvent::CleanProgress {
                    done,
                    total,
                    current_path: current.display().to_string(),
                });
            });

            let history_error = if result.total_bytes_freed > 0
                || result.total_deleted_files > 0
                || result.total_deleted_folders > 0
            {
                record_cleanup_session_to(
                    &history_path,
                    result.total_bytes_freed,
                    &result.total_freed_formatted,
                    result.total_deleted_files,
                    result.total_deleted_folders,
                    result.total_skipped_locked_files,
                    result.used_recycle_bin,
                    &result.details,
                )
                .err()
            } else {
                None
            };

            let _ = tx.send(WorkerEvent::CleanFinished {
                result,
                history_error,
            });
        });
    }

    fn start_empty_recycle_bin(&mut self) {
        if self.is_emptying_bin {
            return;
        }
        self.is_emptying_bin = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = empty_windows_recycle_bin();
            let _ = tx.send(WorkerEvent::RecycleBinEmptied(res));
        });
    }

    fn poll_worker_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WorkerEvent::AdvisorFinished { gen_id, data } => {
                    if gen_id != self.advisor_gen_id {
                        continue;
                    }
                    self.is_loading_advisor = false;
                    self.selected_advisor_ids.clear();
                    for item in &data.safe {
                        if item.default_checked {
                            self.selected_advisor_ids.insert(item.id.clone());
                        }
                    }
                    self.advisor_data = Some(data);
                }
                WorkerEvent::TreeScanFinished { scan_id, result } => {
                    if scan_id != self.scan_gen_id {
                        continue;
                    }
                    self.is_scanning_tree = false;
                    self.scan_progress = None;
                    match result {
                        Ok(tree) => {
                            if tree.cancelled {
                                self.banner = Some(StatusBanner {
                                    text: "Scan cancelled. Showing partial results indexed so far."
                                        .to_string(),
                                    is_error: false,
                                });
                            }
                            self.scan_error = None;
                            self.tree_data = Some(tree);
                        }
                        Err(err) => {
                            self.scan_error = Some(err);
                            self.tree_data = None;
                        }
                    }
                }
                WorkerEvent::CleanProgress {
                    done,
                    total,
                    current_path,
                } => {
                    if let Some(modal) = &mut self.clean_modal {
                        modal.progress_done = done;
                        modal.progress_total = total;
                        modal.progress_current = current_path;
                    }
                }
                WorkerEvent::CleanFinished {
                    result,
                    history_error,
                } => {
                    if let Some(modal) = &mut self.clean_modal {
                        modal.is_cleaning = false;
                        modal.progress_done = modal.progress_total;
                        modal.result = Some(result);
                    }
                    self.reload_history();
                    self.reload_drives();
                    if let Some(err) = history_error {
                        self.banner = Some(StatusBanner {
                            text: format!("Cleanup finished, but failed saving history: {err}"),
                            is_error: true,
                        });
                    }
                }
                WorkerEvent::RecycleBinEmptied(res) => {
                    self.is_emptying_bin = false;
                    match res {
                        Ok(()) => {
                            let msg =
                                "Windows Recycle Bin emptied. Physical drive space updated."
                                    .to_string();
                            if let Some(modal) = &mut self.clean_modal {
                                modal.recycle_bin_message = Some(msg.clone());
                            }
                            self.banner = Some(StatusBanner {
                                text: msg,
                                is_error: false,
                            });
                            self.reload_drives();
                        }
                        Err(err) => {
                            self.banner = Some(StatusBanner {
                                text: format!("Could not empty Recycle Bin: {err}"),
                                is_error: true,
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        // Escape closes modals (except while an active delete pass is running)
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.explainer_modal.open {
                self.explainer_modal.open = false;
                return;
            }
            if let Some(modal) = &self.clean_modal
                && !modal.is_cleaning
            {
                let refresh = modal.result.is_some();
                actions.push(UiAction::CloseCleanModal { refresh });
                return;
            }
        }

        // Skip navigation hotkeys while typing in a text input
        if ctx.wants_keyboard_input() {
            return;
        }

        ctx.input(|i| {
            if i.key_pressed(egui::Key::F5) {
                actions.push(UiAction::RefreshAll);
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Num1) {
                actions.push(UiAction::SelectTab(ActiveTab::Advisor));
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Num2) {
                actions.push(UiAction::SelectTab(ActiveTab::Explorer));
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Num3) {
                actions.push(UiAction::SelectTab(ActiveTab::History));
            }
            if self.active_tab == ActiveTab::Explorer
                && i.modifiers.alt
                && i.key_pressed(egui::Key::ArrowUp)
            {
                actions.push(UiAction::NavigateParent);
            }
        });
    }

    fn handle_actions(&mut self, actions: Vec<UiAction>) {
        for action in actions {
            match action {
                UiAction::SelectTab(tab) => {
                    self.active_tab = tab;
                    if tab == ActiveTab::History {
                        self.reload_history();
                    }
                }
                UiAction::SelectDrive(letter) => {
                    if self.selected_drive != letter {
                        self.selected_drive = letter.clone();
                        let root = PathBuf::from(format!("{letter}:\\"));
                        self.start_advisor_scan(&letter);
                        self.start_tree_scan(root);
                    }
                }
                UiAction::PickCustomFolder => {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title("Select folder to analyze in DiskLens")
                        .pick_folder()
                    {
                        self.active_tab = ActiveTab::Explorer;
                        self.start_tree_scan(folder);
                    }
                }
                UiAction::NavigateFolder(path) => {
                    self.active_tab = ActiveTab::Explorer;
                    self.start_tree_scan(path);
                }
                UiAction::NavigateParent => {
                    if let Some(parent) = self.current_scan_path.parent() {
                        let parent_buf = parent.to_path_buf();
                        if !parent_buf.as_os_str().is_empty() {
                            self.start_tree_scan(parent_buf);
                        }
                    }
                }
                UiAction::CancelScan => self.cancel_active_scan(),
                UiAction::RefreshAll => {
                    self.reload_drives();
                    self.reload_history();
                    let drive = self.selected_drive.clone();
                    let path = self.current_scan_path.clone();
                    self.start_advisor_scan(&drive);
                    self.start_tree_scan(path);
                }
                UiAction::OpenInExplorer(path) => {
                    if let Err(err) = open_in_explorer(&path) {
                        self.banner = Some(StatusBanner {
                            text: err,
                            is_error: true,
                        });
                    }
                }
                UiAction::ExplainPath(path) => {
                    let explanation = analyze_directory_purpose(&path);
                    self.explainer_modal.query_input = path.display().to_string();
                    self.explainer_modal.explanation = Some(explanation);
                    self.explainer_modal.open = true;
                }
                UiAction::OpenExplainer => {
                    if self.explainer_modal.explanation.is_none() {
                        let path = self.current_scan_path.clone();
                        self.explainer_modal.query_input = path.display().to_string();
                        self.explainer_modal.explanation = Some(analyze_directory_purpose(&path));
                    }
                    self.explainer_modal.open = true;
                }
                UiAction::SelectAdvisorZone(zone) => {
                    self.active_zone = zone;
                }
                UiAction::ToggleAdvisorItem(id) => {
                    if !self.selected_advisor_ids.remove(&id) {
                        self.selected_advisor_ids.insert(id);
                    }
                }
                UiAction::SelectAllSafe => {
                    if let Some(data) = &self.advisor_data {
                        for item in &data.safe {
                            self.selected_advisor_ids.insert(item.id.clone());
                        }
                    }
                }
                UiAction::DeselectAll => {
                    self.selected_advisor_ids.clear();
                }
                UiAction::ToggleExpandPaths(id) => {
                    if !self.expanded_advisor_paths.remove(&id) {
                        self.expanded_advisor_paths.insert(id);
                    }
                }
                UiAction::OpenCleanModalFromAdvisor => {
                    if let Some(data) = &self.advisor_data {
                        let targets: Vec<CleanTargetItem> = data
                            .safe
                            .iter()
                            .chain(data.review.iter())
                            .filter(|item| self.selected_advisor_ids.contains(&item.id))
                            .map(|item| CleanTargetItem {
                                title: item.title.clone(),
                                paths: item.paths.clone(),
                                size_bytes: item.total_bytes,
                            })
                            .collect();
                        if !targets.is_empty() {
                            self.clean_modal = Some(CleanModalState::new(targets));
                        }
                    }
                }
                UiAction::OpenCleanModalForPath {
                    title,
                    path,
                    size_bytes,
                } => {
                    self.clean_modal = Some(CleanModalState::new(vec![CleanTargetItem {
                        title,
                        paths: vec![path],
                        size_bytes,
                    }]));
                }
                UiAction::StartClean {
                    paths,
                    use_recycle_bin,
                } => {
                    self.start_clean_job(paths, use_recycle_bin);
                }
                UiAction::CloseCleanModal { refresh } => {
                    self.clean_modal = None;
                    if refresh {
                        self.reload_drives();
                        self.reload_history();
                        let drive = self.selected_drive.clone();
                        let path = self.current_scan_path.clone();
                        self.start_advisor_scan(&drive);
                        self.start_tree_scan(path);
                    }
                }
                UiAction::EmptyRecycleBin => {
                    self.start_empty_recycle_bin();
                }
                UiAction::ToggleHistorySession(id) => {
                    if !self.expanded_history_sessions.remove(&id) {
                        self.expanded_history_sessions.insert(id);
                    }
                }
                UiAction::ConfirmClearHistory => {
                    if let Err(err) = clear_history_at(&self.history_path) {
                        self.banner = Some(StatusBanner {
                            text: err,
                            is_error: true,
                        });
                    } else {
                        self.expanded_history_sessions.clear();
                        self.reload_history();
                        self.banner = Some(StatusBanner {
                            text: "Cleanup history cleared.".to_string(),
                            is_error: false,
                        });
                    }
                }
                UiAction::DismissBanner => {
                    self.banner = None;
                }
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.is_scanning_tree
            || self.is_loading_advisor
            || self.is_emptying_bin
            || self.clean_modal.as_ref().is_some_and(|m| m.is_cleaning)
    }
}

impl eframe::App for DiskLensApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker_events();

        if self.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);

        // Top Navigation Bar
        ui::top_bar::show(
            ctx,
            &self.drives,
            &self.selected_drive,
            self.active_tab,
            self.advisor_data.as_ref(),
            self.history.total_sessions,
            self.is_busy(),
            &mut actions,
        );

        // Main Workspace
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                // Dismissable notification banner (real runtime messages only)
                if let Some(ref banner) = self.banner {
                    let (fg, bg, border) = if banner.is_error {
                        (ui::PROTECTED_FG, ui::PROTECTED_BG, ui::PROTECTED_BORDER)
                    } else {
                        (ui::ACCENT_TEXT, ui::ACCENT_SOFT, ui::ACCENT)
                    };
                    egui::Frame::NONE
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&banner.text).size(12.0).color(fg));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Dismiss")
                                                        .size(11.0)
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::NONE),
                                            )
                                            .clicked()
                                        {
                                            actions.push(UiAction::DismissBanner);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }

                // Drive Status & Live Scan Progress Strip (Advisor + Explorer)
                if self.active_tab != ActiveTab::History {
                    let current_drive = self
                        .drives
                        .iter()
                        .find(|d| d.letter == self.selected_drive)
                        .or_else(|| self.drives.first());
                    let snap = self.scan_progress.as_ref().map(|p| p.snapshot());

                    ui::drive_bar::show(
                        ui,
                        current_drive,
                        self.active_tab,
                        self.advisor_data.as_ref(),
                        self.is_scanning_tree,
                        snap.as_ref(),
                        &mut actions,
                    );
                    ui.add_space(10.0);
                }

                // Active Tab View
                match self.active_tab {
                    ActiveTab::Advisor => {
                        ui::advisor::show(
                            ui,
                            self.advisor_data.as_ref(),
                            self.is_loading_advisor,
                            self.active_zone,
                            &self.selected_advisor_ids,
                            &self.expanded_advisor_paths,
                            &mut actions,
                        );
                    }
                    ActiveTab::Explorer => {
                        ui::explorer::show(
                            ui,
                            self.tree_data.as_ref(),
                            &self.current_scan_path,
                            self.is_scanning_tree,
                            self.scan_error.as_deref(),
                            &mut self.search_query,
                            &mut actions,
                        );
                    }
                    ActiveTab::History => {
                        ui::history::show(
                            ui,
                            &self.history,
                            &self.expanded_history_sessions,
                            &mut self.confirm_clear_history,
                            self.is_emptying_bin,
                            &mut actions,
                        );
                    }
                }
            });

        // Modals
        if let Some(modal) = &mut self.clean_modal {
            ui::modals::show_clean_modal(ctx, modal, self.is_emptying_bin, &mut actions);
        }
        ui::modals::show_explainer_modal(ctx, &mut self.explainer_modal, &mut actions);

        self.handle_actions(actions);
    }
}
