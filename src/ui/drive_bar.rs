use crate::advisor::AdvisorData;
use crate::scanner::{DriveInfo, ScanProgressSnapshot, format_size};
use crate::ui::{
    self, ACCENT, ActiveTab, BG_INSET, BORDER_SUBTLE, PROTECTED_BG, PROTECTED_BORDER,
    PROTECTED_FG, REVIEW_BG, REVIEW_BORDER, REVIEW_FG, SAFE_BG, SAFE_BORDER, SAFE_FG, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, UiAction,
};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    drive: Option<&DriveInfo>,
    active_tab: ActiveTab,
    advisor: Option<&AdvisorData>,
    is_scanning_tree: bool,
    scan_snapshot: Option<&ScanProgressSnapshot>,
    actions: &mut Vec<UiAction>,
) {
    let Some(drive) = drive else {
        ui::card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("Detecting storage drives...")
                    .size(13.0)
                    .color(TEXT_SECONDARY),
            );
        });
        return;
    };

    let is_critical = drive.free_percent < 10.0;
    let is_warning = !is_critical && drive.free_percent < 25.0;

    let (status_label, status_fg, status_bg, status_border, bar_color) = if is_critical {
        (
            "Critical (<10% Free)",
            PROTECTED_FG,
            PROTECTED_BG,
            PROTECTED_BORDER,
            PROTECTED_FG,
        )
    } else if is_warning {
        (
            "Low Space (<25% Free)",
            REVIEW_FG,
            REVIEW_BG,
            REVIEW_BORDER,
            REVIEW_FG,
        )
    } else {
        ("Healthy", SAFE_FG, SAFE_BG, SAFE_BORDER, ACCENT)
    };

    ui::card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            // Left: Drive title + metadata
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} ({}:)", drive.label, drive.letter))
                            .size(16.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui::status_tag(ui, status_label, status_fg, status_bg, status_border);
                });
                ui.label(
                    RichText::new(format!(
                        "{}  |  {}  |  Root: {}",
                        drive.filesystem, drive.drive_type, drive.path
                    ))
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            });

            // Right: Numeric KPI trio
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (free_bg, free_border, free_fg) = if is_critical {
                    (PROTECTED_BG, PROTECTED_BORDER, PROTECTED_FG)
                } else {
                    (SAFE_BG, SAFE_BORDER, SAFE_FG)
                };
                metric_box(
                    ui,
                    "Free Space",
                    &format!("{} ({:.1}%)", drive.free_formatted, drive.free_percent),
                    free_fg,
                    free_bg,
                    free_border,
                );
                metric_box(
                    ui,
                    "Used",
                    &format!("{} ({:.1}%)", drive.used_formatted, drive.used_percent),
                    TEXT_PRIMARY,
                    BG_INSET,
                    BORDER_SUBTLE,
                );
                metric_box(
                    ui,
                    "Capacity",
                    &drive.total_formatted,
                    TEXT_PRIMARY,
                    BG_INSET,
                    BORDER_SUBTLE,
                );
            });
        });

        ui.add_space(10.0);

        // Capacity bar
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Drive Usage")
                    .size(11.5)
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{:.1}% used  |  {} available",
                        drive.used_percent, drive.free_formatted
                    ))
                    .size(11.5)
                    .monospace()
                    .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(3.0);
        let avail_w = ui.available_width().max(120.0);
        ui::paint_bar(
            ui,
            avail_w,
            10.0,
            (drive.used_percent / 100.0) as f32,
            bar_color,
        );

        // Live scan progress strip when parallel scanner is active
        if is_scanning_tree && let Some(snap) = scan_snapshot {
            ui.add_space(10.0);
            ui::inset_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Parallel scan active: {} files | {} folders | {} indexed",
                                snap.files_scanned,
                                snap.dirs_scanned,
                                format_size(snap.bytes_scanned)
                            ))
                            .size(12.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                        );
                        if !snap.current_path.is_empty() {
                            ui.label(
                                RichText::new(ui::shorten_path(&snap.current_path, 95))
                                    .size(11.0)
                                    .monospace()
                                    .color(TEXT_MUTED),
                            );
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::danger_button(ui, "Cancel Scan").clicked() {
                            actions.push(UiAction::CancelScan);
                        }
                    });
                });
            });
        } else if active_tab == ActiveTab::Explorer
            && let Some(adv) = advisor
            && adv.summary.total_safe_bytes > 0
        {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Smart Advisor found {} in Green-Zone caches ready for safe cleanup.",
                        adv.summary.total_safe_formatted
                    ))
                    .size(12.0)
                    .color(SAFE_FG),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::secondary_button(ui, "Open Smart Advisor").clicked() {
                        actions.push(UiAction::SelectTab(ActiveTab::Advisor));
                    }
                });
            });
        }
    });
}

fn metric_box(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    value_fg: egui::Color32,
    bg: egui::Color32,
    border: egui::Color32,
) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(label).size(10.5).color(TEXT_MUTED));
                ui.label(
                    RichText::new(value)
                        .size(13.5)
                        .strong()
                        .monospace()
                        .color(value_fg),
                );
            });
        });
}
