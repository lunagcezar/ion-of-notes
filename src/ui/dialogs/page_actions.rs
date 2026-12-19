//! Page actions menu and the version-history window.
//!
//! Both surfaces belong together: version history is opened from the page
//! actions menu and restores through the same `Command` path.

use crate::collab::PageSnapshot;
use crate::i18n;
use crate::model::Workspace;
use crate::ui::commands::AiCommand;
use crate::ui::constants as metrics;
use egui::{Align2, CornerRadius, FontId, Pos2, Sense, Vec2};

use super::super::commands::{Command, SidebarCmd};
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::{
    SurfaceKind, input_field, menu_branch, menu_branch_wide, menu_button, menu_heading,
    popover_frame_compact, surface_frame, tab_button, toggle_button,
};

pub(crate) fn render_page_actions(
    ctx: &egui::Context,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(page) = ws.page(&view.current_page) else {
        return;
    };
    let submenu_open = egui::Popup::is_any_open(ctx);
    if !submenu_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        commands.push(Command::ClosePageActions);
        if let Some(focus) =
            ctx.data(|data| data.get_temp::<egui::Id>(egui::Id::unique("page_actions_focus")))
        {
            ctx.memory_mut(|memory| memory.request_focus(focus));
        }
        return;
    }
    let screen = ctx.viewport_rect();
    let anchor =
        ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::unique("page_actions_anchor")));
    let position = anchor.map_or(
        Pos2::new(
            screen.right() - metrics::SPACE_8,
            screen.top() + metrics::PAGE_ACTIONS_TOP,
        ),
        |anchor| Pos2::new(anchor.right(), anchor.bottom() + metrics::POPOVER_GAP),
    );
    let response = egui::Window::new(("page_actions", page.id.as_str()))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(position)
        .frame(popover_frame_compact(palette))
        .show(ctx, |ui| {
            ui.set_width(metrics::PAGE_ACTIONS_WIDTH);
            let id = ui.scope_id().with("query");
            let mut query = ctx.data(|data| data.get_temp::<String>(id).unwrap_or_default());
            if input_field(
                ui,
                &mut query,
                &crate::i18n::ui_text("Search actions…"),
                ui.available_width(),
                false,
                256,
                palette,
            )
            .changed()
            {
                ctx.data_mut(|data| data.insert_temp(id, query.clone()));
            }
            ui.add_space(metrics::SPACE_6);
            crate::ui::autoscroll::ScrollArea::vertical()
                .max_height(
                    (screen.height() - metrics::PAGE_ACTIONS_TOP - metrics::SPACE_24)
                        .clamp(metrics::SPACE_24, metrics::PAGE_ACTIONS_HEIGHT),
                )
                .show(ui, |ui| {
                    let query = query.trim().to_lowercase();
                    let visible =
                        |label: &str| query.is_empty() || label.to_lowercase().contains(&query);
                    for (key, hint, cmd) in [
                        ("copy_link", "Ctrl+L", Command::CopyLink),
                        ("copy_page_contents", "", Command::CopyPageContents),
                        ("duplicate", "Ctrl+D", Command::DuplicatePage),
                        ("videos", "", Command::OpenVideoViewer),
                        ("upload_video", "", Command::UploadPageVideo),
                    ] {
                        let label = i18n::t(key);
                        if visible(&label) {
                            run_menu_action(ui, &label, hint, cmd, palette, commands);
                        }
                    }
                    let left = egui::RectAlign::LEFT_START;
                    if visible(&i18n::t("move_to")) && !page.locked {
                        menu_branch(ui, &i18n::t("move_to"), left, palette, |ui| {
                            render_move_destinations(ui, ws, page, palette, commands);
                        });
                    }
                    if visible(&i18n::t("version_history")) {
                        run_menu_action(
                            ui,
                            &i18n::t("version_history"),
                            "",
                            Command::OpenVersionHistory,
                            palette,
                            commands,
                        );
                    }
                    let appearance = i18n::t("appearance_layout");
                    if visible(&appearance)
                        || [
                            "font",
                            "small text",
                            "full width",
                            "table of contents",
                            "comments",
                        ]
                        .iter()
                        .any(|name| visible(name))
                    {
                        menu_branch_wide(
                            ui,
                            &appearance,
                            left,
                            metrics::PAGE_ACTIONS_WIDTH,
                            palette,
                            |ui| {
                                menu_heading(ui, &i18n::ui_text("Font style"), palette);
                                ui.horizontal_wrapped(|ui| {
                                    for (label, font) in [
                                        ("Default", crate::model::PageFont::Default),
                                        ("Serif", crate::model::PageFont::Serif),
                                        ("Mono", crate::model::PageFont::Mono),
                                    ] {
                                        if tab_button(
                                            ui,
                                            label,
                                            page.appearance.font == font,
                                            None,
                                            palette,
                                        )
                                        .clicked()
                                        {
                                            commands.push(Command::SetFontStyle(font));
                                        }
                                    }
                                });
                                ui.separator();
                                for (label, on, command) in [
                                    (
                                        "Small text".into(),
                                        page.appearance.small_text,
                                        Command::ToggleSmallText,
                                    ),
                                    (
                                        "Full width".into(),
                                        page.appearance.full_width,
                                        Command::ToggleFullWidth,
                                    ),
                                    (
                                        i18n::t("table_of_contents"),
                                        page.show_toc,
                                        Command::TogglePageToc,
                                    ),
                                    (
                                        i18n::t("page_discussions"),
                                        page.discussions,
                                        Command::TogglePageDiscussions,
                                    ),
                                ] {
                                    if toggle_button(ui, &label, on, palette).clicked() {
                                        commands.push(command);
                                    }
                                }
                                menu_branch(ui, &i18n::t("inline_comments"), left, palette, |ui| {
                                    for (label, on) in [("Show", true), ("Hide", false)] {
                                        if menu_button(
                                            ui,
                                            label,
                                            if on == page.inline_comments {
                                                "✓"
                                            } else {
                                                ""
                                            },
                                            palette,
                                        )
                                        .clicked()
                                            && on != page.inline_comments
                                        {
                                            commands.push(Command::TogglePageInlineComments);
                                        }
                                    }
                                });
                            },
                        );
                    }
                    if visible(&i18n::t("use_with_ai")) {
                        menu_branch(ui, &i18n::t("use_with_ai"), left, palette, |ui| {
                            run_menu_action(
                                ui,
                                "Open AI assistant",
                                "",
                                Command::Ai(AiCommand::OpenAiChat),
                                palette,
                                commands,
                            );
                        });
                    }
                    if visible("Notify me")
                        && let Some(profile) = &view.settings.account.profile
                        && !profile.email.is_empty()
                        && !view.settings.account.busy
                    {
                        menu_branch(
                            ui,
                            &crate::i18n::ui_text("Notify me"),
                            left,
                            palette,
                            |ui| {
                                let follows = profile.followed_pages.contains(&page.id);
                                run_menu_action(
                                    ui,
                                    if follows {
                                        "Unfollow page updates"
                                    } else {
                                        "Follow page updates"
                                    },
                                    "",
                                    Command::Account(
                                        crate::ui::account::AccountAction::FollowPage(
                                            page.id.clone(),
                                            !follows,
                                        ),
                                    ),
                                    palette,
                                    commands,
                                );
                            },
                        );
                    }
                    for (label, current, command) in [
                        (
                            i18n::t("available_offline"),
                            view.available_offline,
                            Command::ToggleAvailableOffline,
                        ),
                        (i18n::t("lock_page"), page.locked, Command::ToggleLockPage),
                    ] {
                        if visible(&label) && toggle_button(ui, &label, current, palette).clicked()
                        {
                            commands.push(command);
                        }
                    }
                    let trash = i18n::t("move_to_trash");
                    if visible(&trash) && !page.locked {
                        run_menu_action(
                            ui,
                            &trash,
                            "",
                            Command::DeletePage(page.id.clone()),
                            palette,
                            commands,
                        );
                    }
                    if visible(&i18n::t("more")) {
                        menu_branch(ui, &i18n::t("more"), left, palette, |ui| {
                            for (label, command) in [
                                (
                                    i18n::t("add_subpage"),
                                    Command::BeginChildPage(page.id.clone()),
                                ),
                                (i18n::t("archive"), Command::TogglePageArchive),
                                (
                                    i18n::t("show_hide_sidebar"),
                                    Command::Sidebar(SidebarCmd::Toggle),
                                ),
                            ] {
                                run_menu_action(ui, &label, "", command, palette, commands);
                            }
                        });
                    }
                    if query.is_empty() {
                        ui.separator();
                        menu_heading(ui, &i18n::t("last_edited"), palette);
                        ui.label(
                            egui::RichText::new(&page.updated_at)
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {}",
                                page.plain_text().split_whitespace().count(),
                                i18n::t("words")
                            ))
                            .size(metrics::FONT_CAPTION)
                            .color(palette.muted),
                        );
                    }
                    if let Some(status) = &view.page_status {
                        ui.colored_label(palette.accent, status);
                    }
                });
        });
    if let Some(response) = response
        && !submenu_open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|point| !response.response.rect.contains(point))
        })
    {
        commands.push(Command::ClosePageActions);
    }
}

fn run_menu_action(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    command: Command,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if menu_button(ui, label, hint, palette).clicked() {
        commands.push(command);
        commands.push(Command::ClosePageActions);
        ui.close();
    }
}

// ---- Version history (spec-015) -------------------------------------------

/// A short human-readable preview of a stored page snapshot.
fn snapshot_preview(snapshot: &PageSnapshot) -> String {
    match snapshot.restore_page() {
        Ok(page) => {
            let body = page.plain_text_prefix(221);
            let body = if body.chars().count() > 220 {
                format!("{}…", body.chars().take(220).collect::<String>())
            } else {
                body
            };
            if body.is_empty() {
                page.title.clone()
            } else {
                format!("{}\n\n{}", page.title, body)
            }
        }
        Err(_) => snapshot
            .encoded()
            .map(|encoded| encoded.chars().take(220).collect())
            .unwrap_or_else(|error| error.to_string()),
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
        .frame(surface_frame(palette, SurfaceKind::Dialog))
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
                    egui::RichText::new(crate::i18n::ui_text(
                        "No versions have been recorded for this page yet.",
                    ))
                    .size(metrics::FONT_ROW)
                    .color(palette.muted),
                );
                return;
            }

            crate::ui::autoscroll::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("version_list")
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
                                view.settings.timestamp(&version.updated_at)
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
                    egui::RichText::new(crate::i18n::ui_text("Snapshot preview"))
                        .size(metrics::FONT_CAPTION)
                        .strong()
                        .color(palette.text),
                );
                ui.add_space(metrics::SPACE_4);
                crate::ui::autoscroll::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("version_preview")
                    .max_height(metrics::SPACE_120)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(snapshot_preview(&version.snapshot))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    });
                ui.add_space(metrics::SPACE_8);
                if ui
                    .add(egui::Button::new(crate::i18n::ui_text(
                        "Restore this version",
                    )))
                    .clicked()
                {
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

pub(in crate::ui) fn render_move_destinations(
    ui: &mut egui::Ui,
    ws: &Workspace,
    page: &crate::model::Page,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ui.ctx().viewport_rect();
    run_menu_action(
        ui,
        "Workspace root",
        "",
        Command::MovePage {
            id: page.id.clone(),
            parent: None,
        },
        palette,
        commands,
    );
    crate::ui::autoscroll::ScrollArea::vertical()
        .max_height(screen.height() / 2.0)
        .show(ui, |ui| {
            for parent in ws
                .pages
                .iter()
                .filter(|p| p.id != page.id && !p.trashed && !p.archived)
            {
                let mut cursor = parent.parent.as_deref();
                let mut remaining = ws.pages.len();
                while let Some(id) = cursor {
                    if id == page.id || remaining == 0 {
                        break;
                    }
                    remaining -= 1;
                    cursor = ws.page(id).and_then(|p| p.parent.as_deref());
                }
                if cursor.is_none() {
                    run_menu_action(
                        ui,
                        &parent.title,
                        "",
                        Command::MovePage {
                            id: page.id.clone(),
                            parent: Some(parent.id.clone()),
                        },
                        palette,
                        commands,
                    );
                }
            }
        });
}
