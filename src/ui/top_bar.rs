use crate::advisor::AdvisorData;
use crate::scanner::DriveInfo;
use crate::ui::{
    self, ACCENT, ACCENT_SOFT, ACCENT_TEXT, ActiveTab, BG_ELEVATED, BG_INSET, BG_SURFACE,
    BORDER_SUBTLE, PROTECTED_FG, SAFE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiAction,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &egui::Context,
    drives: &[DriveInfo],
    selected_drive: &str,
    active_tab: ActiveTab,
    advisor: Option<&AdvisorData>,
    history_count: usize,
    is_busy: bool,
    actions: &mut Vec<UiAction>,
) {
    egui::TopBottomPanel::top("disklens_top_bar")
        .frame(
            egui::Frame::NONE
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(Margin::symmetric(16, 10)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Brand title
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("DiskLens")
                                .size(17.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("v2.0")
                                .size(11.0)
                                .monospace()
                                .color(ACCENT_TEXT),
                        );
                    });
                    ui.label(
                        RichText::new("Native Disk Analyzer & Cleanup Advisor")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });

                ui.add_space(16.0);

                // Primary navigation tabs
                egui::Frame::NONE
                    .fill(BG_INSET)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            let advisor_label = match advisor {
                                Some(a) if a.summary.total_safe_bytes > 0 => {
                                    format!("Smart Advisor (+{})", a.summary.total_safe_formatted)
                                }
                                _ => "Smart Advisor".to_string(),
                            };
                            if nav_tab_button(
                                ui,
                                &advisor_label,
                                active_tab == ActiveTab::Advisor,
                            )
                            .clicked()
                            {
                                actions.push(UiAction::SelectTab(ActiveTab::Advisor));
                            }

                            if nav_tab_button(
                                ui,
                                "Disk Explorer",
                                active_tab == ActiveTab::Explorer,
                            )
                            .clicked()
                            {
                                actions.push(UiAction::SelectTab(ActiveTab::Explorer));
                            }

                            let hist_label = if history_count > 0 {
                                format!("Cleanup History ({history_count})")
                            } else {
                                "Cleanup History".to_string()
                            };
                            if nav_tab_button(ui, &hist_label, active_tab == ActiveTab::History)
                                .clicked()
                            {
                                actions.push(UiAction::SelectTab(ActiveTab::History));
                            }
                        });
                    });

                // Right-aligned drive selector & utility controls
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let refresh_label = if is_busy { "Scanning..." } else { "Refresh" };
                    let refresh_btn = ui.add_enabled(
                        !is_busy,
                        egui::Button::new(RichText::new(refresh_label).size(12.0).color(TEXT_PRIMARY))
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(6)),
                    );
                    if refresh_btn
                        .on_hover_text("Re-scan drives, active folder, and advisor (F5)")
                        .clicked()
                    {
                        actions.push(UiAction::RefreshAll);
                    }

                    if ui::secondary_button(ui, "Explain Path...")
                        .on_hover_text("Inspect any folder path to learn what owns it and if it is safe to delete")
                        .clicked()
                    {
                        actions.push(UiAction::OpenExplainer);
                    }

                    if ui::secondary_button(ui, "Pick Folder...")
                        .on_hover_text("Choose any custom folder to analyze in Disk Explorer")
                        .clicked()
                    {
                        actions.push(UiAction::PickCustomFolder);
                    }

                    // Drive chips (reversed order due to right_to_left layout)
                    if !drives.is_empty() {
                        ui.add_space(4.0);
                        egui::Frame::NONE
                            .fill(BG_INSET)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::same(3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for drive in drives.iter().rev() {
                                        let selected = drive.letter == selected_drive;
                                        let label = if drive.is_critical {
                                            format!("{}: !", drive.letter)
                                        } else {
                                            format!("{}:", drive.letter)
                                        };
                                        let fill = if selected { ACCENT } else { Color32::TRANSPARENT };
                                        let fg = if selected {
                                            Color32::WHITE
                                        } else if drive.is_critical {
                                            PROTECTED_FG
                                        } else {
                                            TEXT_SECONDARY
                                        };

                                        let resp = ui.add(
                                            egui::Button::new(
                                                RichText::new(label).size(12.0).strong().color(fg),
                                            )
                                            .fill(fill)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(5)),
                                        );
                                        let tip = format!(
                                            "{} ({}:) - {} free of {} ({:.1}% free)",
                                            drive.label,
                                            drive.letter,
                                            drive.free_formatted,
                                            drive.total_formatted,
                                            drive.free_percent
                                        );
                                        if resp.on_hover_text(tip).clicked() {
                                            actions.push(UiAction::SelectDrive(drive.letter.clone()));
                                        }
                                    }
                                });
                            });
                    }
                });
            });
        });
}

fn nav_tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let fill = if active { ACCENT_SOFT } else { Color32::TRANSPARENT };
    let stroke = if active {
        Stroke::new(1.0_f32, ACCENT)
    } else {
        Stroke::NONE
    };
    let fg = if active {
        if label.contains("(+") {
            SAFE_FG
        } else {
            Color32::WHITE
        }
    } else {
        TEXT_SECONDARY
    };

    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5)),
    )
}
