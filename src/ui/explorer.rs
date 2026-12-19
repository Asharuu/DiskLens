use crate::cleaner::is_path_safe_to_delete;
use crate::scanner::FileNode;
use crate::ui::{
    self, ACCENT, ACCENT_TEXT, BG_ELEVATED, BG_INSET, BG_SURFACE, BORDER_SUBTLE, PROTECTED_FG,
    REVIEW_FG, SAFE_FG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiAction,
};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use std::path::Path;

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    root_node: Option<&FileNode>,
    current_path: &Path,
    is_loading: bool,
    scan_error: Option<&str>,
    search_query: &mut String,
    actions: &mut Vec<UiAction>,
) {
    ui::card_frame().show(ui, |ui| {
        // Top Explorer Toolbar: Up + Path Breadcrumb + Explorer + Explain + Filter
        ui.horizontal_wrapped(|ui| {
            let can_go_up = current_path.parent().is_some();
            if ui
                .add_enabled(
                    can_go_up,
                    egui::Button::new(RichText::new("Up").size(12.0).strong().color(TEXT_PRIMARY))
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6)),
                )
                .on_hover_text("Navigate to parent folder (Alt+Up)")
                .clicked()
            {
                actions.push(UiAction::NavigateParent);
            }

            // Current path readout
            egui::Frame::NONE
                .fill(BG_INSET)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    let display = current_path.display().to_string();
                    ui.label(
                        RichText::new(ui::shorten_path(&display, 64))
                            .size(12.0)
                            .monospace()
                            .strong()
                            .color(TEXT_PRIMARY),
                    )
                    .on_hover_text(display);
                });

            if ui::secondary_button(ui, "Open Explorer")
                .on_hover_text("Open current directory in Windows File Explorer")
                .clicked()
            {
                actions.push(UiAction::OpenInExplorer(current_path.to_path_buf()));
            }

            if ui::secondary_button(ui, "Explain Folder")
                .on_hover_text("Explain what owns this directory and whether it is safe to delete")
                .clicked()
            {
                actions.push(UiAction::ExplainPath(current_path.to_path_buf()));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !search_query.is_empty() && ui.small_button("Clear").clicked() {
                    search_query.clear();
                }
                ui.add_sized(
                    [200.0, 26.0],
                    egui::TextEdit::singleline(search_query)
                        .hint_text("Filter files or folders..."),
                );
            });
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        // Error state
        if let Some(err) = scan_error {
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);
                ui.label(
                    RichText::new("Unable to scan directory")
                        .size(14.0)
                        .strong()
                        .color(PROTECTED_FG),
                );
                ui.label(RichText::new(err).size(12.0).color(TEXT_SECONDARY));
                ui.add_space(10.0);
                if ui::secondary_button(ui, "Pick Another Folder...").clicked() {
                    actions.push(UiAction::PickCustomFolder);
                }
                ui.add_space(28.0);
            });
            return;
        }

        // Initial loading state (before any tree exists)
        if is_loading && root_node.is_none() {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.spinner();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Scanning folder hierarchy across worker threads...")
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("You can cancel anytime from the progress bar above.")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(40.0);
            });
            return;
        }

        let Some(root) = root_node else {
            ui.vertical_centered(|ui| {
                ui.add_space(36.0);
                ui.label(
                    RichText::new("Select a drive or pick a folder to begin scanning.")
                        .size(13.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(36.0);
            });
            return;
        };

        // Table column header
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Name (Largest First)")
                    .size(11.0)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Actions").size(11.0).strong().color(TEXT_MUTED));
                ui.add_space(92.0);
                ui.label(RichText::new("Size").size(11.0).strong().color(TEXT_MUTED));
                ui.add_space(48.0);
                ui.label(RichText::new("Share").size(11.0).strong().color(TEXT_MUTED));
            });
        });
        ui.add_space(4.0);

        let query = search_query.trim().to_lowercase();
        let filtered: Vec<&FileNode> = root
            .children
            .iter()
            .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query))
            .collect();

        let scroll_h = (ui.available_height() - 34.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("explorer_tree_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if filtered.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(28.0);
                        let msg = if query.is_empty() {
                            "This directory is empty or access is restricted."
                        } else {
                            "No items match your search filter."
                        };
                        ui.label(RichText::new(msg).size(13.0).color(TEXT_MUTED));
                        ui.add_space(28.0);
                    });
                } else {
                    for item in &filtered {
                        render_tree_row(ui, item, actions);
                        ui.add_space(3.0);
                    }
                }
            });

        // Footer stats
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let status_note = if root.cancelled {
                " (Partial result - scan cancelled)"
            } else {
                ""
            };
            ui.label(
                RichText::new(format!(
                    "{} items shown  |  Total indexed: {} ({} files, {} folders) in {:.2}s{}",
                    filtered.len(),
                    root.size_formatted,
                    root.file_count,
                    root.folder_count,
                    root.scan_duration_secs,
                    status_note
                ))
                .size(11.5)
                .color(TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("Click any folder name to drill down")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });
    });
}

fn render_tree_row(ui: &mut egui::Ui, item: &FileNode, actions: &mut Vec<UiAction>) {
    let row_frame = egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 6));

    row_frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            // Left: Type badge + clickable name (if directory)
            let (kind_tag, kind_color) = if item.is_dir {
                ("DIR ", ACCENT_TEXT)
            } else {
                file_kind_badge(&item.extension)
            };

            ui.label(
                RichText::new(kind_tag)
                    .size(10.5)
                    .monospace()
                    .strong()
                    .color(kind_color),
            );

            let display_name = ui::shorten_path(&item.name, 46);
            if item.is_dir {
                let link = ui.add(
                    egui::Button::new(
                        RichText::new(&display_name)
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
                );
                if link.on_hover_text("Click to drill into folder").clicked() {
                    actions.push(UiAction::NavigateFolder(item.path.clone()));
                }
            } else {
                ui.label(RichText::new(&display_name).size(12.5).color(TEXT_SECONDARY))
                    .on_hover_text(&item.name);
            }

            // Right side: Actions | Size | Percentage + Bar
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let deletable = is_path_safe_to_delete(&item.path);
                if deletable {
                    if ui
                        .small_button("Clean")
                        .on_hover_text("Open safe deletion dialog for this item")
                        .clicked()
                    {
                        actions.push(UiAction::OpenCleanModalForPath {
                            title: item.name.clone(),
                            path: item.path.clone(),
                            size_bytes: item.size_bytes,
                        });
                    }
                } else {
                    ui.label(
                        RichText::new("Locked")
                            .size(10.5)
                            .strong()
                            .color(PROTECTED_FG),
                    )
                    .on_hover_text("Protected Windows system path (Red Zone)");
                }

                if ui
                    .small_button("Open")
                    .on_hover_text("Reveal in Windows File Explorer")
                    .clicked()
                {
                    actions.push(UiAction::OpenInExplorer(item.path.clone()));
                }

                if ui
                    .small_button("?")
                    .on_hover_text("Explain this folder or file")
                    .clicked()
                {
                    actions.push(UiAction::ExplainPath(item.path.clone()));
                }

                ui.add_space(6.0);

                // Formatted size
                ui.add_sized(
                    [82.0, 18.0],
                    egui::Label::new(
                        RichText::new(&item.size_formatted)
                            .size(12.0)
                            .strong()
                            .monospace()
                            .color(TEXT_PRIMARY),
                    ),
                );

                // Percentage text
                ui.add_sized(
                    [46.0, 18.0],
                    egui::Label::new(
                        RichText::new(format!("{:5.1}%", item.percentage))
                            .size(11.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    ),
                );

                // Relative size bar
                let bar_color = if item.percentage >= 50.0 {
                    REVIEW_FG
                } else if item.is_dir {
                    ACCENT
                } else {
                    SAFE_FG
                };
                ui::paint_bar(ui, 110.0, 7.0, (item.percentage / 100.0) as f32, bar_color);
            });
        });
    });
}

fn file_kind_badge(ext: &str) -> (&'static str, egui::Color32) {
    match ext {
        ".mp4" | ".mkv" | ".mov" | ".avi" | ".webm" => ("VID ", REVIEW_FG),
        ".mp3" | ".wav" | ".flac" | ".ogg" => ("AUD ", SAFE_FG),
        ".zip" | ".rar" | ".7z" | ".tar" | ".gz" | ".iso" => ("ARC ", REVIEW_FG),
        ".exe" | ".msi" | ".dll" | ".sys" => ("BIN ", PROTECTED_FG),
        ".rs" | ".py" | ".ts" | ".tsx" | ".js" | ".json" | ".toml" => ("CODE", ACCENT_TEXT),
        _ => ("FILE", TEXT_MUTED),
    }
}
