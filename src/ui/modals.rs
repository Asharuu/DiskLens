use crate::cleaner::CleanResult;
use crate::explainer::DirectoryExplanation;
use crate::scanner::format_size;
use crate::ui::{
    self, ACCENT, ACCENT_TEXT, BG_INSET, BG_SURFACE, BORDER_STRONG, BORDER_SUBTLE, PROTECTED_BG,
    PROTECTED_BORDER, PROTECTED_FG, REVIEW_BG, REVIEW_BORDER, REVIEW_FG, SAFE_BG, SAFE_BORDER,
    SAFE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiAction,
};
use eframe::egui::{self, Align2, Color32, CornerRadius, Margin, RichText, Stroke};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct CleanTargetItem {
    pub title: String,
    pub paths: Vec<PathBuf>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct CleanModalState {
    pub items: Vec<CleanTargetItem>,
    pub use_recycle_bin: bool,
    pub confirm_permanent: bool,
    pub is_cleaning: bool,
    pub progress_done: usize,
    pub progress_total: usize,
    pub progress_current: String,
    pub result: Option<CleanResult>,
    pub recycle_bin_message: Option<String>,
}

impl CleanModalState {
    pub fn new(items: Vec<CleanTargetItem>) -> Self {
        Self {
            items,
            // Default to Windows Recycle Bin for maximum safety; Permanent Delete requires explicit switch + confirmation.
            use_recycle_bin: true,
            confirm_permanent: false,
            is_cleaning: false,
            progress_done: 0,
            progress_total: 0,
            progress_current: String::new(),
            result: None,
            recycle_bin_message: None,
        }
    }

    pub fn total_bytes(&self) -> u64 {
        self.items.iter().map(|i| i.size_bytes).sum()
    }

    pub fn all_paths(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .flat_map(|i| i.paths.iter().cloned())
            .collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExplainerModalState {
    pub open: bool,
    pub query_input: String,
    pub explanation: Option<DirectoryExplanation>,
}

/// Render the Safe Cleanup confirmation, progress, and completion modal.
pub fn show_clean_modal(
    ctx: &egui::Context,
    modal: &mut CleanModalState,
    is_emptying_bin: bool,
    actions: &mut Vec<UiAction>,
) {
    let title = if modal.result.is_some() {
        "Cleanup Complete"
    } else if modal.is_cleaning {
        "Cleaning Selected Targets..."
    } else {
        "Confirm Safe Cleanup"
    };

    egui::Window::new(title)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .fixed_size([540.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| {
            if let Some(ref res) = modal.result {
                // Result Summary View
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Storage Reclaimed")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new(format!("+{}", res.total_freed_formatted))
                            .size(28.0)
                            .strong()
                            .monospace()
                            .color(SAFE_FG),
                    );
                });

                ui.add_space(10.0);

                ui.columns(2, |cols| {
                    ui::inset_frame().show(&mut cols[0], |ui| {
                        ui.label(RichText::new("Removed").size(11.0).color(TEXT_MUTED));
                        ui.label(
                            RichText::new(format!(
                                "{} files, {} folders",
                                res.total_deleted_files, res.total_deleted_folders
                            ))
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                        );
                    });

                    ui::inset_frame().show(&mut cols[1], |ui| {
                        ui.label(RichText::new("Method").size(11.0).color(TEXT_MUTED));
                        ui.label(
                            RichText::new(if res.used_recycle_bin {
                                "Windows Recycle Bin"
                            } else {
                                "Permanent Delete"
                            })
                            .size(12.5)
                            .strong()
                            .color(ACCENT_TEXT),
                        );
                    });
                });

                ui.add_space(10.0);

                if res.used_recycle_bin {
                    egui::Frame::NONE
                        .fill(REVIEW_BG)
                        .stroke(Stroke::new(1.0_f32, REVIEW_BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Moved safely to Windows Recycle Bin")
                                    .size(12.0)
                                    .strong()
                                    .color(REVIEW_FG),
                            );
                            ui.label(
                                RichText::new(
                                    "You can restore files from Recycle Bin anytime. Physical free disk space updates once Recycle Bin is emptied.",
                                )
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                            );
                            ui.add_space(6.0);
                            if let Some(ref msg) = modal.recycle_bin_message {
                                ui.label(RichText::new(msg).size(11.5).strong().color(SAFE_FG));
                            } else {
                                let label = if is_emptying_bin {
                                    "Emptying Recycle Bin..."
                                } else {
                                    "Empty Recycle Bin Now"
                                };
                                if ui
                                    .add_enabled(!is_emptying_bin, egui::Button::new(label))
                                    .clicked()
                                {
                                    actions.push(UiAction::EmptyRecycleBin);
                                }
                            }
                        });
                } else {
                    egui::Frame::NONE
                        .fill(SAFE_BG)
                        .stroke(Stroke::new(1.0_f32, SAFE_BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "Permanent deletion finished. Reclaimed drive space is available immediately.",
                                )
                                .size(12.0)
                                .color(SAFE_FG),
                            );
                        });
                }

                if res.total_skipped_locked_files > 0 {
                    ui.add_space(8.0);
                    ui::inset_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Note: {} locked items were skipped because an active app (e.g. Chrome/Edge) currently holds them open. Close those apps and re-run to clear the remainder.",
                                res.total_skipped_locked_files
                            ))
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                        );
                    });
                }

                let blocked_count = res
                    .details
                    .iter()
                    .filter(|d| d.status == "blocked")
                    .count();
                if blocked_count > 0 {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(PROTECTED_BG)
                        .stroke(Stroke::new(1.0_f32, PROTECTED_BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Security Barrier blocked {blocked_count} protected system path(s)."
                                ))
                                .size(12.0)
                                .strong()
                                .color(PROTECTED_FG),
                            );
                        });
                }

                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::primary_button(ui, "Done & Refresh").clicked() {
                        actions.push(UiAction::CloseCleanModal { refresh: true });
                    }
                });
            } else if modal.is_cleaning {
                // Live Progress View
                ui.vertical_centered(|ui| {
                    ui.add_space(12.0);
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Processing target {} of {}...",
                            modal.progress_done.min(modal.progress_total),
                            modal.progress_total.max(1)
                        ))
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                    if !modal.progress_current.is_empty() {
                        ui.label(
                            RichText::new(ui::shorten_path(&modal.progress_current, 68))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.add_space(10.0);
                    let frac = if modal.progress_total > 0 {
                        modal.progress_done as f32 / modal.progress_total as f32
                    } else {
                        0.15
                    };
                    ui::paint_bar(ui, 480.0, 10.0, frac, ACCENT);
                    ui.add_space(12.0);
                });
            } else {
                // Pre-clean Confirmation View
                let total_bytes = modal.total_bytes();
                let path_count = modal.all_paths().len();

                ui::inset_frame().show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "Tip: Close Chrome/Edge before clearing browser caches so Windows does not lock active cache files.",
                        )
                        .size(11.5)
                        .color(ACCENT_TEXT),
                    );
                });

                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .max_height(130.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for item in &modal.items {
                            ui::inset_frame().show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(ui::shorten_path(&item.title, 48))
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format_size(item.size_bytes))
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
                    });

                ui.add_space(8.0);

                egui::Frame::NONE
                    .fill(SAFE_BG)
                    .stroke(Stroke::new(1.0_f32, SAFE_BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Estimated reclaim ({path_count} paths):"))
                                    .size(12.0)
                                    .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("+{}", format_size(total_bytes)))
                                            .size(14.5)
                                            .strong()
                                            .monospace()
                                            .color(SAFE_FG),
                                    );
                                },
                            );
                        });
                    });

                ui.add_space(10.0);
                ui.label(
                    RichText::new("Deletion Method")
                        .size(12.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);

                // Method 1: Recycle Bin (Safe Default)
                let rb_border = if modal.use_recycle_bin {
                    ACCENT
                } else {
                    BORDER_SUBTLE
                };
                egui::Frame::NONE
                    .fill(BG_INSET)
                    .stroke(Stroke::new(1.0_f32, rb_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        if ui
                            .radio(
                                modal.use_recycle_bin,
                                RichText::new("Move to Windows Recycle Bin (Recommended / Restorable)")
                                    .size(12.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            )
                            .clicked()
                        {
                            modal.use_recycle_bin = true;
                            modal.confirm_permanent = false;
                        }
                        ui.label(
                            RichText::new(
                                "Files can be recovered from Recycle Bin if needed. Empty Recycle Bin afterwards to reclaim physical capacity.",
                            )
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });

                ui.add_space(6.0);

                // Method 2: Permanent Delete (Requires Explicit Checkbox Confirmation)
                let perm_border = if !modal.use_recycle_bin {
                    PROTECTED_BORDER
                } else {
                    BORDER_SUBTLE
                };
                let perm_bg = if !modal.use_recycle_bin {
                    PROTECTED_BG
                } else {
                    BG_INSET
                };
                egui::Frame::NONE
                    .fill(perm_bg)
                    .stroke(Stroke::new(1.0_f32, perm_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        if ui
                            .radio(
                                !modal.use_recycle_bin,
                                RichText::new("Permanent Delete (Bypass Recycle Bin - Instant Space)")
                                    .size(12.5)
                                    .strong()
                                    .color(if !modal.use_recycle_bin {
                                        PROTECTED_FG
                                    } else {
                                        TEXT_PRIMARY
                                    }),
                            )
                            .clicked()
                        {
                            modal.use_recycle_bin = false;
                        }
                        ui.label(
                            RichText::new(
                                "Bypasses Recycle Bin and frees physical drive space immediately. Deleted files cannot be restored.",
                            )
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                        if !modal.use_recycle_bin {
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut modal.confirm_permanent,
                                RichText::new(
                                    "I understand permanent deletion cannot be undone.",
                                )
                                .size(11.5)
                                .strong()
                                .color(PROTECTED_FG),
                            );
                        }
                    });

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_proceed = modal.use_recycle_bin || modal.confirm_permanent;
                        let action_label = if modal.use_recycle_bin {
                            format!("Move to Recycle Bin (+{})", format_size(total_bytes))
                        } else {
                            format!("Permanently Delete (+{})", format_size(total_bytes))
                        };

                        let btn_fill = if modal.use_recycle_bin {
                            ACCENT
                        } else {
                            Color32::from_rgb(185, 28, 28)
                        };
                        let start_btn = ui.add_enabled(
                            can_proceed,
                            egui::Button::new(
                                RichText::new(action_label)
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(btn_fill)
                            .corner_radius(CornerRadius::same(6)),
                        );
                        if start_btn.clicked() {
                            actions.push(UiAction::StartClean {
                                paths: modal.all_paths(),
                                use_recycle_bin: modal.use_recycle_bin,
                            });
                        }

                        if ui::secondary_button(ui, "Cancel").clicked() {
                            actions.push(UiAction::CloseCleanModal { refresh: false });
                        }
                    });
                });
            }
        });
}

/// Render the Folder Explainer ("Directory Intelligence") modal.
pub fn show_explainer_modal(
    ctx: &egui::Context,
    state: &mut ExplainerModalState,
    actions: &mut Vec<UiAction>,
) {
    if !state.open {
        return;
    }

    let mut stay_open = true;
    egui::Window::new("Folder Explainer & Safety Inspector")
        .open(&mut stay_open)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .fixed_size([560.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| {
            // Custom path query bar
            ui.horizontal(|ui| {
                let edit = ui.add_sized(
                    [390.0, 28.0],
                    egui::TextEdit::singleline(&mut state.query_input)
                        .hint_text("Enter or paste any folder path (e.g. C:\\Windows or D:\\Capcut)"),
                );
                let submitted =
                    edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                if (ui::primary_button(ui, "Analyze").clicked() || submitted)
                    && !state.query_input.trim().is_empty()
                {
                    actions.push(UiAction::ExplainPath(PathBuf::from(
                        state.query_input.trim(),
                    )));
                }

                if ui::secondary_button(ui, "Browse")
                    .on_hover_text("Select a folder from Windows File Dialog")
                    .clicked()
                    && let Some(picked) = rfd::FileDialog::new().pick_folder()
                {
                    state.query_input = picked.display().to_string();
                    actions.push(UiAction::ExplainPath(picked));
                }
            });

            ui.add_space(12.0);

            if let Some(ref exp) = state.explanation {
                let (fg, bg, border) = ui::zone_colors(exp.category);

                ui::inset_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui::status_tag(
                                ui,
                                &format!("Owner: {}", exp.owner),
                                ACCENT_TEXT,
                                BG_SURFACE,
                                BORDER_SUBTLE,
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(&exp.title)
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            ui::status_tag(ui, &exp.safety_label, fg, bg, border);
                        });
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(ui::shorten_path(&exp.path, 66))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        )
                        .on_hover_text(&exp.path);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if exp.exists && ui.small_button("Open Explorer").clicked() {
                                actions.push(UiAction::OpenInExplorer(PathBuf::from(&exp.path)));
                            }
                        });
                    });
                });

                ui.add_space(10.0);

                detail_block(
                    ui,
                    "What This Directory Does",
                    &format!("{}\n{}", exp.summary, exp.purpose),
                    TEXT_SECONDARY,
                    BG_INSET,
                    BORDER_SUBTLE,
                );
                ui.add_space(8.0);

                detail_block(
                    ui,
                    "Impact If Deleted",
                    &exp.if_deleted,
                    fg,
                    bg,
                    border,
                );
                ui.add_space(8.0);

                detail_block(
                    ui,
                    "Recommendation",
                    &exp.recommendation,
                    TEXT_PRIMARY,
                    BG_INSET,
                    BORDER_SUBTLE,
                );
            } else {
                ui::inset_frame().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("Paste any folder path above or click '?' in Disk Explorer")
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(18.0);
                    });
                });
            }

            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::secondary_button(ui, "Close (Esc)").clicked() {
                    state.open = false;
                }
            });
        });

    if !stay_open {
        state.open = false;
    }
}

fn detail_block(
    ui: &mut egui::Ui,
    heading: &str,
    body: &str,
    fg: Color32,
    bg: Color32,
    border: Color32,
) {
    ui.label(RichText::new(heading).size(12.0).strong().color(TEXT_PRIMARY));
    ui.add_space(3.0);
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(body).size(12.0).color(fg));
        });
}
