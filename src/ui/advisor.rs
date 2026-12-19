use crate::advisor::{AdvisorData, RecommendationItem};
use crate::explainer::SafetyZone;
use crate::scanner::format_size;
use crate::ui::{
    self, ACCENT, ACCENT_TEXT, BG_ELEVATED, BG_INSET, BG_SURFACE, BORDER_STRONG, BORDER_SUBTLE,
    PROTECTED_BG, PROTECTED_BORDER, PROTECTED_FG, REVIEW_BG, REVIEW_BORDER, REVIEW_FG, SAFE_BG,
    SAFE_BORDER, SAFE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiAction,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use std::collections::HashSet;

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    advisor: Option<&AdvisorData>,
    is_loading: bool,
    active_zone: SafetyZone,
    selected_ids: &HashSet<String>,
    expanded_ids: &HashSet<String>,
    actions: &mut Vec<UiAction>,
) {
    if is_loading && advisor.is_none() {
        ui::card_frame().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(32.0);
                ui.spinner();
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Analyzing browser caches, temporary directories, and system protections...",
                    )
                    .size(13.5)
                    .strong()
                    .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("Categorizing findings into Green, Yellow, and Red safety zones.")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(32.0);
            });
        });
        return;
    }

    let Some(data) = advisor else {
        ui::card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("No recommendation data loaded yet. Click Refresh to scan.")
                    .color(TEXT_SECONDARY),
            );
        });
        return;
    };

    // Reclaimable Overview Strip
    ui::card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Smart Cleanup Advisor")
                        .size(15.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Detects browser caches, update leftovers, old profiles, and temp junk while locking Windows system files.",
                    )
                    .size(12.0)
                    .color(TEXT_SECONDARY),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui::inset_frame().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Total Reclaimable")
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(&data.summary.total_reclaimable_formatted)
                                .size(18.0)
                                .strong()
                                .monospace()
                                .color(SAFE_FG),
                        );
                    });
                });
            });
        });
    });

    ui.add_space(8.0);

    // 3 Safety Zone Switcher + Quick Selection Helpers
    ui.horizontal_wrapped(|ui| {
        egui::Frame::NONE
            .fill(BG_INSET)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if zone_tab(
                        ui,
                        &format!(
                            "Green: Safe to Delete ({})",
                            data.summary.total_safe_formatted
                        ),
                        active_zone == SafetyZone::Safe,
                        SAFE_FG,
                        SAFE_BG,
                        SAFE_BORDER,
                    )
                    .clicked()
                    {
                        actions.push(UiAction::SelectAdvisorZone(SafetyZone::Safe));
                    }

                    if zone_tab(
                        ui,
                        &format!(
                            "Yellow: Review Needed ({})",
                            data.summary.total_review_formatted
                        ),
                        active_zone == SafetyZone::Review,
                        REVIEW_FG,
                        REVIEW_BG,
                        REVIEW_BORDER,
                    )
                    .clicked()
                    {
                        actions.push(UiAction::SelectAdvisorZone(SafetyZone::Review));
                    }

                    if zone_tab(
                        ui,
                        &format!(
                            "Red: System Protected ({} Locked)",
                            data.summary.protected_items_count
                        ),
                        active_zone == SafetyZone::Protected,
                        PROTECTED_FG,
                        PROTECTED_BG,
                        PROTECTED_BORDER,
                    )
                    .clicked()
                    {
                        actions.push(UiAction::SelectAdvisorZone(SafetyZone::Protected));
                    }
                });
            });

        if active_zone != SafetyZone::Protected {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::secondary_button(ui, "Deselect All").clicked() {
                    actions.push(UiAction::DeselectAll);
                }
                if ui::secondary_button(ui, "Select All Safe").clicked() {
                    actions.push(UiAction::SelectAllSafe);
                }
            });
        }
    });

    ui.add_space(6.0);

    let items: &[RecommendationItem] = match active_zone {
        SafetyZone::Safe => &data.safe,
        SafetyZone::Review => &data.review,
        SafetyZone::Protected => &data.protected,
    };

    // Reserve room for sticky action bar if items are selected
    let selected_items: Vec<&RecommendationItem> = data
        .safe
        .iter()
        .chain(data.review.iter())
        .filter(|i| selected_ids.contains(&i.id))
        .collect();
    let total_selected_bytes: u64 = selected_items.iter().map(|i| i.total_bytes).sum();
    let reserve_bottom = if selected_items.is_empty() { 8.0 } else { 68.0 };

    let scroll_h = (ui.available_height() - reserve_bottom).max(160.0);
    egui::ScrollArea::vertical()
        .id_salt("advisor_items_scroll")
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if items.is_empty() {
                ui::card_frame().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new("No items detected in this zone.")
                                .size(14.0)
                                .strong()
                                .color(SAFE_FG),
                        );
                        ui.label(
                            RichText::new(
                                "Your storage is already clean for every rule in this category.",
                            )
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                        ui.add_space(24.0);
                    });
                });
            } else {
                for item in items {
                    let is_selected = selected_ids.contains(&item.id);
                    let is_expanded = expanded_ids.contains(&item.id);
                    render_recommendation_card(ui, item, is_selected, is_expanded, actions);
                    ui.add_space(8.0);
                }
            }
        });

    // Bottom Action Bar when 1+ safe/review items are checked
    if !selected_items.is_empty() {
        ui.add_space(6.0);
        egui::Frame::NONE
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} categories selected for cleanup",
                                selected_items.len()
                            ))
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "+{} ready to reclaim",
                                format_size(total_selected_bytes)
                            ))
                            .size(14.5)
                            .strong()
                            .monospace()
                            .color(SAFE_FG),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::primary_button(ui, "Clean Selected...").clicked() {
                            actions.push(UiAction::OpenCleanModalFromAdvisor);
                        }
                    });
                });
            });
    }
}

fn zone_tab(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    fg: Color32,
    bg: Color32,
    border: Color32,
) -> egui::Response {
    let fill = if active { bg } else { Color32::TRANSPARENT };
    let stroke = if active {
        Stroke::new(1.0_f32, border)
    } else {
        Stroke::NONE
    };
    let text_color = if active { fg } else { TEXT_SECONDARY };
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).strong().color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5)),
    )
}

fn render_recommendation_card(
    ui: &mut egui::Ui,
    item: &RecommendationItem,
    is_selected: bool,
    is_expanded: bool,
    actions: &mut Vec<UiAction>,
) {
    let is_protected = item.category == SafetyZone::Protected;
    let (zone_fg, zone_bg, zone_border) = ui::zone_colors(item.category);

    let frame_fill = if is_protected {
        Color32::from_rgb(30, 18, 22)
    } else if is_selected {
        Color32::from_rgb(22, 31, 46)
    } else {
        BG_SURFACE
    };
    let frame_border = if is_protected {
        PROTECTED_BORDER
    } else if is_selected {
        ACCENT
    } else {
        BORDER_SUBTLE
    };

    egui::Frame::NONE
        .fill(frame_fill)
        .stroke(Stroke::new(1.0_f32, frame_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Left control: Checkbox (Safe/Review) or LOCKED badge (Protected)
                if is_protected {
                    ui::status_tag(ui, "LOCKED", PROTECTED_FG, PROTECTED_BG, PROTECTED_BORDER);
                } else {
                    let mut checked = is_selected;
                    if ui.checkbox(&mut checked, "").changed() {
                        actions.push(UiAction::ToggleAdvisorItem(item.id.clone()));
                    }
                }

                // Title & App Tag
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui::status_tag(ui, &item.app, ACCENT_TEXT, BG_INSET, BORDER_SUBTLE);
                        ui.label(
                            RichText::new(&item.title)
                                .size(13.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    });
                });

                // Right-aligned size & safety score
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let score_label = if is_protected {
                        "System Core".to_string()
                    } else {
                        format!("Safety {}%", item.safety_score)
                    };
                    ui::status_tag(ui, &score_label, zone_fg, zone_bg, zone_border);

                    egui::Frame::NONE
                        .fill(BG_INSET)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&item.total_formatted)
                                    .size(13.0)
                                    .strong()
                                    .monospace()
                                    .color(TEXT_PRIMARY),
                            );
                        });
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(&item.description)
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );

            ui.add_space(4.0);
            ui::inset_frame().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Impact:").size(11.5).strong().color(zone_fg));
                    ui.label(RichText::new(&item.impact).size(11.5).color(TEXT_SECONDARY));
                });
            });

            // Path chips with Explain + Open in Explorer buttons
            if !item.paths.is_empty() {
                ui.add_space(6.0);
                let visible_count = if is_expanded {
                    item.paths.len()
                } else {
                    item.paths.len().min(2)
                };

                for p in item.paths.iter().take(visible_count) {
                    let p_str = p.display().to_string();
                    egui::Frame::NONE
                        .fill(BG_INSET)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(ui::shorten_path(&p_str, 78))
                                        .size(11.0)
                                        .monospace()
                                        .color(TEXT_SECONDARY),
                                )
                                .on_hover_text(&p_str);

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button("Explorer")
                                            .on_hover_text("Open path in Windows File Explorer")
                                            .clicked()
                                        {
                                            actions.push(UiAction::OpenInExplorer(p.clone()));
                                        }
                                        if ui
                                            .small_button("Explain")
                                            .on_hover_text("Inspect owner, purpose, and deletion safety")
                                            .clicked()
                                        {
                                            actions.push(UiAction::ExplainPath(p.clone()));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(3.0);
                }

                if item.paths.len() > 2 {
                    let toggle_text = if is_expanded {
                        "Hide extra paths".to_string()
                    } else {
                        format!("Show +{} more paths", item.paths.len() - 2)
                    };
                    if ui.small_button(toggle_text).clicked() {
                        actions.push(UiAction::ToggleExpandPaths(item.id.clone()));
                    }
                }
            }
        });
}
