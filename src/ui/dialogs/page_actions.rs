//! Page actions menu and the version-history window.
//!
//! Both surfaces belong together: version history is opened from the page
//! actions menu and restores through the same `Command` path.

use crate::i18n;
use crate::model::{Page, Workspace};
use crate::ui::constants as metrics;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Sense, Stroke, Vec2};

use super::super::commands::{Command, FontStyle, SidebarCmd};
use super::super::format::format_timestamp;
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::{menu_button, toggle_button};

fn action_items(view: &ViewState) -> Vec<(String, &'static str, Command)> {
    vec![
        (i18n::t("copy_link"), "Ctrl+L", Command::CopyLink),
        (i18n::t("copy_page_contents"), "", Command::CopyPageContents),
        (i18n::t("duplicate"), "Ctrl+D", Command::DuplicatePage),
        (
            i18n::t("add_subpage"),
            "",
            Command::NewPage(Some(view.current_page.clone())),
        ),
        (
            i18n::t("move_to"),
            "Ctrl+Shift+P",
            Command::SetPageStatus(i18n::t("move_unavailable")),
        ),
        (i18n::t("version_history"), "", Command::OpenVersionHistory),
        (
            i18n::t("updates_analytics"),
            "",
            Command::SetPageStatus(i18n::t("updates_unavailable")),
        ),
        (
            i18n::t("suggest_edits"),
            "",
            Command::SetPageStatus(i18n::t("suggest_unavailable")),
        ),
        (i18n::t("use_with_ai"), "", Command::OpenAiChat),
        (
            i18n::t("notify_me"),
            "Comments",
            Command::SetPageStatus(i18n::t("notify_unavailable")),
        ),
        (i18n::t("archive"), "", Command::TogglePageArchive),
        (
            i18n::t("move_to_trash"),
            "",
            Command::DeletePage(view.current_page.clone()),
        ),
        (
            i18n::t("show_hide_sidebar"),
            "Ctrl+\\",
            Command::Sidebar(SidebarCmd::Toggle),
        ),
        (
            i18n::t("more"),
            "",
            Command::SetPageStatus(i18n::t("more_unavailable")),
        ),
    ]
}

pub(crate) fn render_page_actions(
    ctx: &egui::Context,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let resp = egui::Window::new("page_actions")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::PAGE_ACTIONS_WIDTH,
            metrics::PAGE_ACTIONS_HEIGHT,
        ))
        .fixed_pos(Pos2::new(
            screen.right() - metrics::PAGE_ACTIONS_RIGHT_INSET,
            screen.top() + metrics::PAGE_ACTIONS_TOP,
        ))
        .frame(
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(metrics::DIALOG_RADIUS))
                .inner_margin(Margin::same(metrics::DIALOG_PADDING as i8))
                .stroke(Stroke::new(metrics::STROKE_HAIRLINE, palette.border)),
        )
        .show(ctx, |ui| {
            // Search actions field (filters the list below).
            let id = egui::Id::unique("page_actions_query");
            let mut query: String = ctx.data(|d| d.get_temp(id).unwrap_or_default());
            let field = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search actions...")
                    .text_color(palette.text),
            );
            if field.changed() {
                ctx.data_mut(|d| d.insert_temp(id, query.clone()));
            }
            ui.add_space(metrics::SPACE_8);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let q = query.trim().to_lowercase();
                    for (label, hint, command) in action_items(view) {
                        if !q.is_empty() && !label.to_lowercase().contains(&q) {
                            continue;
                        }
                        if menu_button(ui, &label, hint, palette).clicked() {
                            let keep_open = matches!(
                                command,
                                Command::SetPageStatus(_)
                                    | Command::CopyPageContents
                                    | Command::TogglePageArchive
                            );
                            commands.push(command);
                            if !keep_open {
                                commands.push(Command::ClosePageActions);
                            }
                        }
                    }
                    ui.add_space(metrics::SPACE_8);
                    ui.separator();
                    ui.add_space(metrics::SPACE_6);

                    if q.is_empty() {
                        // Appearance & layout.
                        ui.label(
                            egui::RichText::new(i18n::t("appearance_layout"))
                                .size(metrics::FONT_MICRO)
                                .color(palette.muted),
                        );
                        ui.add_space(metrics::SPACE_4);
                        ui.horizontal(|ui| {
                            for (label, style) in [
                                ("Default", FontStyle::Default),
                                ("Serif", FontStyle::Serif),
                                ("Mono", FontStyle::Mono),
                            ] {
                                let active = view.settings.font_style == style;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(label)
                                                .size(metrics::FONT_CAPTION)
                                                .color(if active {
                                                    palette.text
                                                } else {
                                                    palette.muted
                                                }),
                                        )
                                        .fill(if active {
                                            palette.selected
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(CornerRadius::same(5)),
                                    )
                                    .clicked()
                                {
                                    commands.push(Command::SetFontStyle(style));
                                }
                            }
                        });
                        ui.add_space(metrics::SPACE_4);
                        if toggle_button(ui, "Small text", view.settings.small_text, palette)
                            .clicked()
                        {
                            commands.push(Command::ToggleSmallText);
                        }
                        if toggle_button(ui, "Full width", view.settings.full_width, palette)
                            .clicked()
                        {
                            commands.push(Command::ToggleFullWidth);
                        }
                        let page = ws.page(&view.current_page);
                        let show_toc = page.map(|p| p.show_toc).unwrap_or(false);
                        let discussions = page.map(|p| p.discussions).unwrap_or(false);
                        let inline_comments = page.map(|p| p.inline_comments).unwrap_or(false);
                        let archived = page.map(|p| p.archived).unwrap_or(false);
                        if toggle_button(ui, &i18n::t("table_of_contents"), show_toc, palette)
                            .clicked()
                        {
                            commands.push(Command::TogglePageToc);
                        }
                        if toggle_button(ui, &i18n::t("page_discussions"), discussions, palette)
                            .clicked()
                        {
                            commands.push(Command::TogglePageDiscussions);
                        }
                        if toggle_button(ui, &i18n::t("inline_comments"), inline_comments, palette)
                            .clicked()
                        {
                            commands.push(Command::TogglePageInlineComments);
                        }
                        if toggle_button(ui, &i18n::t("archived"), archived, palette).clicked() {
                            commands.push(Command::TogglePageArchive);
                        }
                        if toggle_button(
                            ui,
                            &i18n::t("available_offline"),
                            view.available_offline,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::ToggleAvailableOffline);
                        }
                        if toggle_button(ui, &i18n::t("lock_page"), view.lock_page, palette)
                            .clicked()
                        {
                            commands.push(Command::ToggleLockPage);
                        }
                        ui.add_space(metrics::SPACE_8);
                        ui.separator();
                        ui.add_space(metrics::SPACE_6);

                        // Last edited footer.
                        let words = ws
                            .page(&view.current_page)
                            .map(|p| p.plain_text().split_whitespace().count())
                            .unwrap_or(0);
                        ui.label(
                            egui::RichText::new(i18n::t("last_edited"))
                                .size(metrics::FONT_MICRO)
                                .color(palette.muted),
                        );
                        ui.add_space(2.0);
                        let updated = ws
                            .page(&view.current_page)
                            .map(|page| page.updated_at.clone())
                            .unwrap_or_else(|| "just now".to_string());
                        ui.label(
                            egui::RichText::new(updated)
                                .size(metrics::FONT_MICRO)
                                .color(palette.text),
                        );
                        ui.label(
                            egui::RichText::new(format!("{words} {}", i18n::t("words")))
                                .size(metrics::FONT_MICRO)
                                .color(palette.muted),
                        );
                        if let Some(status) = &view.page_status {
                            ui.add_space(metrics::SPACE_4);
                            ui.label(
                                egui::RichText::new(status)
                                    .size(metrics::FONT_MICRO)
                                    .color(palette.accent),
                            );
                        }
                    }
                });
        });
    if let Some(inner) = resp
        && ctx.input(|i| i.pointer.any_click())
        && ctx.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| !inner.response.rect.contains(p))
        })
    {
        commands.push(Command::ClosePageActions);
    }
}

// ---- Version history (spec-015) -------------------------------------------

/// A short human-readable preview of a stored page snapshot.
fn snapshot_preview(snapshot: &str) -> String {
    match serde_json::from_str::<Page>(snapshot) {
        Ok(page) => {
            let body = page.plain_text();
            let body = if body.chars().count() > 220 {
                format!("{}…", body.chars().take(220).collect::<String>())
            } else {
                body
            };
            if body.is_empty() {
                page.title
            } else {
                format!("{}\n\n{}", page.title, body)
            }
        }
        Err(_) => snapshot.chars().take(220).collect(),
    }
}

pub(crate) fn render_version_history(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let resp = egui::Window::new("version_history")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::VERSION_DIALOG_WIDTH,
            metrics::VERSION_DIALOG_HEIGHT,
        ))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(metrics::DIALOG_RADIUS))
                .inner_margin(Margin::same(metrics::DIALOG_WIDE_PADDING as i8))
                .stroke(Stroke::new(metrics::STROKE_HAIRLINE, palette.border)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Version history")
                        .font(strong_font(metrics::FONT_VERSION_TITLE))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(metrics::FONT_CLOSE)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::CloseVersionHistory);
                    }
                });
            });
            ui.add_space(metrics::SPACE_8);
            ui.separator();
            ui.add_space(metrics::SPACE_8);

            if view.versions.is_empty() {
                ui.label(
                    egui::RichText::new("No versions have been recorded for this page yet.")
                        .size(metrics::FONT_ROW)
                        .color(palette.muted),
                );
                return;
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(250.0)
                .show(ui, |ui| {
                    for (index, version) in view.versions.iter().enumerate() {
                        let selected = index == view.version_selected;
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 46.0),
                            Sense::click(),
                        );
                        if selected || response.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(metrics::ROW_RADIUS),
                                if selected {
                                    palette.selected
                                } else {
                                    palette.hover
                                },
                            );
                        }
                        ui.painter().text(
                            rect.min + Vec2::new(metrics::SPACE_10, metrics::SPACE_14),
                            Align2::LEFT_CENTER,
                            format!("Version {} · {}", version.version, version.title),
                            FontId::proportional(metrics::FONT_ROW),
                            palette.text,
                        );
                        ui.painter().text(
                            rect.min + Vec2::new(metrics::SPACE_10, metrics::SPACE_32),
                            Align2::LEFT_CENTER,
                            format!(
                                "{} · {}",
                                version.actor,
                                format_timestamp(&version.updated_at, view.settings.time_format)
                            ),
                            FontId::proportional(metrics::FONT_MICRO),
                            palette.muted,
                        );
                        if response.clicked() {
                            commands.push(Command::SetVersionSelected(index));
                        }
                    }
                });

            ui.add_space(metrics::SPACE_10);
            ui.separator();
            ui.add_space(metrics::SPACE_8);
            if let Some(version) = view.versions.get(view.version_selected) {
                ui.label(
                    egui::RichText::new("Snapshot preview")
                        .size(metrics::FONT_CAPTION)
                        .strong()
                        .color(palette.text),
                );
                ui.add_space(metrics::SPACE_4);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(metrics::SPACE_120)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(snapshot_preview(&version.snapshot))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    });
                ui.add_space(metrics::SPACE_8);
                if ui.add(egui::Button::new("Restore this version")).clicked() {
                    commands.push(Command::RestoreVersion(view.version_selected));
                }
            }
        });

    if let Some(inner) = resp
        && ctx.input(|i| i.pointer.any_click())
        && ctx.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| !inner.response.rect.contains(p))
        })
    {
        commands.push(Command::CloseVersionHistory);
    }
}
