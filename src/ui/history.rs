use crate::history::{HistoryEntry, HistorySummary};
use crate::ui::{
    self, ACCENT_TEXT, BG_INSET, BG_SURFACE, BORDER_SUBTLE, PROTECTED_BG, PROTECTED_BORDER,
    PROTECTED_FG, SAFE_BG, SAFE_BORDER, SAFE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    UiAction,
};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use std::collections::HashSet;
use std::path::PathBuf;

pub fn show(
    ui: &mut egui::Ui,
    history: &HistorySummary,
    expanded_sessions: &HashSet<String>,
    confirm_clear: &mut bool,
    is_emptying_bin: bool,
    actions: &mut Vec<UiAction>,
) {
    // Summary Header + Utilities
    ui::card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Cleanup History")
                        .size(16.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Persistent record of every DiskLens cleanup session saved in cleanup_history.json.",
                    )
                    .size(12.0)
                    .color(TEXT_SECONDARY),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !history.entries.is_empty() && !*confirm_clear {
                    if ui::secondary_button(ui, "Clear History").clicked() {
                        *confirm_clear = true;
                    }
                }

                let bin_label = if is_emptying_bin {
                    "Emptying Recycle Bin..."
                } else {
                    "Empty Recycle Bin"
                };
                if ui
                    .add_enabled(
                        !is_emptying_bin,
                        egui::Button::new(RichText::new(bin_label).size(12.0).color(TEXT_PRIMARY))
                            .fill(ui::BG_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(6)),
                    )
                    .on_hover_text("Empty the Windows Recycle Bin across all drives immediately")
                    .clicked()
                {
                    actions.push(UiAction::EmptyRecycleBin);
                }
            });
        });

        // Inline Clear Confirmation
        if *confirm_clear {
            ui.add_space(10.0);
            egui::Frame::NONE
                .fill(PROTECTED_BG)
                .stroke(Stroke::new(1.0_f32, PROTECTED_BORDER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(
                                "Erase all recorded cleanup history entries? This cannot be undone.",
                            )
                            .size(12.0)
                            .color(PROTECTED_FG),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui::danger_button(ui, "Yes, Clear All").clicked() {
                                *confirm_clear = false;
                                actions.push(UiAction::ConfirmClearHistory);
                            }
                            if ui::secondary_button(ui, "Cancel").clicked() {
                                *confirm_clear = false;
                            }
                        });
                    });
                });
        }

        ui.add_space(12.0);

        // 3 All-Time Metric Cards (real persisted totals)
        ui.columns(3, |cols| {
            stat_card(
                &mut cols[0],
                "Total Reclaimed (All Time)",
                &format!("+{}", history.total_all_time_formatted),
                SAFE_FG,
                SAFE_BG,
                SAFE_BORDER,
            );
            stat_card(
                &mut cols[1],
                "Cleanup Sessions",
                &format!("{}", history.total_sessions),
                TEXT_PRIMARY,
                BG_INSET,
                BORDER_SUBTLE,
            );
            stat_card(
                &mut cols[2],
                "Files Cleaned",
                &format!("{}", history.total_files_cleaned),
                ACCENT_TEXT,
                BG_INSET,
                BORDER_SUBTLE,
            );
        });
    });

    ui.add_space(8.0);

    // Sessions Scroll List
    let scroll_h = ui.available_height().max(180.0);
    egui::ScrollArea::vertical()
        .id_salt("history_sessions_scroll")
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if history.entries.is_empty() {
                ui::card_frame().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(32.0);
                        ui.label(
                            RichText::new("No cleanup sessions recorded yet")
                                .size(14.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(
                                "Run a cleanup from Smart Advisor or Disk Explorer and every reclaimed folder will be logged here.",
                            )
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                        ui.add_space(32.0);
                    });
                });
            } else {
                for entry in &history.entries {
                    let is_expanded = expanded_sessions.contains(&entry.id);
                    render_session_card(ui, entry, is_expanded, actions);
                    ui.add_space(6.0);
                }
            }
        });
}

fn stat_card(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    value_fg: egui::Color32,
    bg: egui::Color32,
    border: egui::Color32,
) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(11.0).color(TEXT_MUTED));
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .size(18.0)
                    .strong()
                    .monospace()
                    .color(value_fg),
            );
        });
}

fn render_session_card(
    ui: &mut egui::Ui,
    entry: &HistoryEntry,
    is_expanded: bool,
    actions: &mut Vec<UiAction>,
) {
    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Disk Cleanup Session")
                                .size(13.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        let method_label = if entry.used_recycle_bin {
                            "Recycle Bin"
                        } else {
                            "Permanent"
                        };
                        ui::status_tag(ui, method_label, ACCENT_TEXT, BG_INSET, BORDER_SUBTLE);
                    });
                    ui.label(
                        RichText::new(format!(
                            "{}  |  {}  |  {} items  |  {} files",
                            entry.formatted_date,
                            entry.formatted_time,
                            entry.items.len(),
                            entry.deleted_files
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle_label = if is_expanded { "Hide" } else { "Details" };
                    if ui::secondary_button(ui, toggle_label).clicked() {
                        actions.push(UiAction::ToggleHistorySession(entry.id.clone()));
                    }

                    egui::Frame::NONE
                        .fill(SAFE_BG)
                        .stroke(Stroke::new(1.0_f32, SAFE_BORDER))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(9, 4))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("+{}", entry.total_freed_formatted))
                                    .size(13.0)
                                    .strong()
                                    .monospace()
                                    .color(SAFE_FG),
                            );
                        });
                });
            });

            if is_expanded {
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                for item in &entry.items {
                    ui::inset_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&item.name)
                                        .size(12.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(ui::shorten_path(&item.path, 76))
                                        .size(10.5)
                                        .monospace()
                                        .color(TEXT_MUTED),
                                )
                                .on_hover_text(&item.path);
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let p = PathBuf::from(&item.path);
                                    if p.exists() && ui.small_button("Open").clicked() {
                                        actions.push(UiAction::OpenInExplorer(p));
                                    }
                                    ui.label(
                                        RichText::new(format!("+{}", item.size_freed))
                                            .size(12.0)
                                            .strong()
                                            .monospace()
                                            .color(SAFE_FG),
                                    );
                                },
                            );
                        });
                    });
                    ui.add_space(3.0);
                }

                if entry.skipped_locked_files > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Skipped {} locked files safely (in use by active processes).",
                            entry.skipped_locked_files
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                }
            }
        });
}
