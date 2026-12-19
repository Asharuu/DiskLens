pub mod advisor;
pub mod drive_bar;
pub mod explorer;
pub mod history;
pub mod modals;
pub mod top_bar;

use crate::explainer::SafetyZone;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;

// Core neutral surfaces (high-contrast dark instrument palette)
pub const BG_CANVAS: Color32 = Color32::from_rgb(14, 17, 23);
pub const BG_SURFACE: Color32 = Color32::from_rgb(22, 27, 34);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 35, 48);
pub const BG_INSET: Color32 = Color32::from_rgb(11, 14, 20);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(40, 48, 61);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(58, 70, 88);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 237, 243);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 165, 180);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(112, 125, 142);

// Single primary interactive accent (Steel Blue)
pub const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(28, 48, 82);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(147, 197, 253);

// Semantic status colors (used strictly for safety zones & disk health)
pub const SAFE_FG: Color32 = Color32::from_rgb(52, 211, 153);
pub const SAFE_BG: Color32 = Color32::from_rgb(15, 42, 33);
pub const SAFE_BORDER: Color32 = Color32::from_rgb(31, 110, 82);

pub const REVIEW_FG: Color32 = Color32::from_rgb(251, 191, 36);
pub const REVIEW_BG: Color32 = Color32::from_rgb(46, 35, 15);
pub const REVIEW_BORDER: Color32 = Color32::from_rgb(138, 97, 24);

pub const PROTECTED_FG: Color32 = Color32::from_rgb(248, 113, 113);
pub const PROTECTED_BG: Color32 = Color32::from_rgb(48, 20, 24);
pub const PROTECTED_BORDER: Color32 = Color32::from_rgb(140, 44, 52);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Advisor,
    Explorer,
    History,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    SelectTab(ActiveTab),
    SelectDrive(String),
    PickCustomFolder,
    NavigateFolder(PathBuf),
    NavigateParent,
    CancelScan,
    RefreshAll,
    OpenInExplorer(PathBuf),
    ExplainPath(PathBuf),
    OpenExplainer,
    SelectAdvisorZone(SafetyZone),
    ToggleAdvisorItem(String),
    SelectAllSafe,
    DeselectAll,
    ToggleExpandPaths(String),
    OpenCleanModalFromAdvisor,
    OpenCleanModalForPath {
        title: String,
        path: PathBuf,
        size_bytes: u64,
    },
    StartClean {
        paths: Vec<PathBuf>,
        use_recycle_bin: bool,
    },
    CloseCleanModal {
        refresh: bool,
    },
    EmptyRecycleBin,
    ToggleHistorySession(String),
    ConfirmClearHistory,
    DismissBanner,
}

/// Apply DiskLens custom dark theme visuals to the egui context.
pub fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_SURFACE;
    visuals.panel_fill = BG_CANVAS;
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.extreme_bg_color = BG_INSET;
    visuals.code_bg_color = BG_INSET;
    visuals.override_text_color = Some(TEXT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 48, 66);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 48, 66);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = ACCENT_SOFT;
    visuals.widgets.active.weak_bg_fill = ACCENT_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(10);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.scroll.bar_width = 8.0;
    ctx.set_style(style);
}

pub fn zone_colors(zone: SafetyZone) -> (Color32, Color32, Color32) {
    match zone {
        SafetyZone::Safe => (SAFE_FG, SAFE_BG, SAFE_BORDER),
        SafetyZone::Review => (REVIEW_FG, REVIEW_BG, REVIEW_BORDER),
        SafetyZone::Protected => (PROTECTED_FG, PROTECTED_BG, PROTECTED_BORDER),
    }
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
}

pub fn inset_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 7))
}

/// Render a compact semantic status tag (used only for real status/zone labels).
pub fn status_tag(ui: &mut egui::Ui, label: &str, fg: Color32, bg: Color32, border: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(11.0).strong().color(fg));
        });
}

/// Render a primary accent action button.
pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250)))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Render a subtle secondary action button.
pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).color(TEXT_PRIMARY))
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Render a danger confirmation button (e.g., permanent delete or clear history).
pub fn danger_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).strong().color(Color32::WHITE))
        .fill(Color32::from_rgb(185, 28, 28))
        .stroke(Stroke::new(1.0_f32, PROTECTED_FG))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Paint a crisp horizontal progress / proportion bar.
pub fn paint_bar(ui: &mut egui::Ui, width: f32, height: f32, fraction: f32, fill: Color32) {
    let clamped = fraction.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    let radius = CornerRadius::same((height / 2.0).min(4.0) as u8);
    painter.rect_filled(rect, radius, BG_INSET);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );
    if clamped > 0.0 {
        let fill_w = (rect.width() * clamped).max(3.0).min(rect.width());
        let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        painter.rect_filled(fill_rect, radius, fill);
    }
}

/// Truncate long paths cleanly from the middle so drive prefix and leaf folder stay visible.
pub fn shorten_path(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars || max_chars < 12 {
        return path.to_string();
    }
    let head_len = max_chars / 3;
    let tail_len = max_chars.saturating_sub(head_len + 3);
    let head: String = path.chars().take(head_len).collect();
    let tail: String = path.chars().skip(count - tail_len).collect();
    format!("{head}...{tail}")
}
