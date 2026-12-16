// ---- Library view ---------------------------------------------------------

//! Library table: tabs, page rows and the empty state.

use crate::i18n;
use crate::model::Workspace;
use crate::ui::constants as metrics;
use egui::{Align2, CornerRadius, FontId, Layout, Rect, Sense, Stroke, Vec2};
use std::collections::HashSet;

use super::super::commands::{Command, NewTabChoice, PeekMode, SidebarCmd};
use super::super::icons::{draw_arrow_right, draw_close, draw_link, favorite_glyph, icon_button};
use super::super::library_filter::{library_outline, pages_for_view};
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::primary_button_auto;
use crate::ui::widgets::{name_navigation_row, paint_navigation_label, paint_page_icon};

fn tab_label(tab: &str) -> String {
    match tab {
        "Recents" => i18n::t("recents"),
        "Favorites" => i18n::t("favorites"),
        "Shared" => i18n::t("shared"),
        "Private" => i18n::t("private"),
        "AI Meeting Notes" => i18n::t("ai_meeting_notes"),
        "Agents" => i18n::t("agents"),
        "Templates" => i18n::t("templates"),
        "Archive" => i18n::t("archive_view"),
        "Trash" => i18n::t("trash"),
        _ => tab.to_string(),
    }
}

pub(super) fn render_library(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    render_with_peek(
        ui,
        ws,
        view,
        palette,
        commands,
        |ui, ws, view, palette, commands| {
            render_library_table(ui, ws, view, palette, commands);
        },
    );
}

pub(super) fn render_with_peek(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    body: impl FnOnce(&mut egui::Ui, &mut Workspace, &ViewState, &Palette, &mut Vec<Command>),
) {
    let key = ui.scope_id().with("side_peek_slide");
    let page = view.peek_page.as_ref().filter(|id| ws.page(id).is_some());
    let side = page.filter(|_| view.peek_mode == PeekMode::Side);
    if let Some(side) = side {
        ui.data_mut(|data| data.insert_temp(key, side.clone()));
    }
    let progress =
        ui.ctx()
            .animate_bool_with_time(key, side.is_some(), metrics::PANE_SLIDE.as_secs_f32());
    if progress > 0.0
        && !(view.peek_mode == PeekMode::Center && page.is_some())
        && let Some(id) = ui
            .data(|data| data.get_temp::<String>(key))
            .filter(|id| ws.page(id).is_some())
    {
        let (bounds, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let natural_width = (bounds.width() * 0.45).round();
        let split = bounds.right() - natural_width * progress;
        let divider = metrics::STROKE_HAIRLINE;
        let table = Rect::from_min_max(bounds.min, egui::pos2(split, bounds.bottom()));
        let layout = Layout::top_down(egui::Align::Min);
        let mut table_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("library_table_pane")
                .max_rect(table)
                .layout(layout),
        );
        table_ui.set_clip_rect(ui.clip_rect().intersect(table));
        if view.library_open || id != view.current_page {
            body(&mut table_ui, ws, view, palette, commands);
        }
        ui.painter().vline(
            split + divider / 2.0,
            bounds.y_range(),
            Stroke::new(divider, palette.border),
        );
        let peek = Rect::from_min_size(
            egui::pos2(split + divider, bounds.top()),
            egui::vec2(natural_width, bounds.height()),
        );
        let mut builder = egui::UiBuilder::new()
            .id_salt("library_side_peek")
            .max_rect(peek)
            .layout(layout);
        if side.is_none() {
            builder = builder.disabled();
        }
        let mut peek_ui = ui.new_child(builder);
        peek_ui.set_clip_rect(ui.clip_rect().intersect(peek).intersect(bounds));
        peek_ui.painter().rect_filled(peek, 0, palette.content);
        let mut side_view = view.clone();
        side_view.peek_page = Some(id);
        side_view.peek_mode = PeekMode::Side;
        render_peek_pane(
            &mut peek_ui,
            ws,
            &side_view,
            palette,
            commands,
            peek.width(),
        );
    } else {
        ui.data_mut(|data| data.remove::<String>(key));
        // A document may only register its editor widgets on one layer per
        // frame. Center peek is the sole projection when it opens this page.
        if view.library_open
            || view.peek_mode != PeekMode::Center
            || page != Some(&view.current_page)
        {
            body(ui, ws, view, palette, commands);
        }
    }
    if page.is_some() && view.peek_mode == PeekMode::Center {
        render_center_peek(ui, ws, view, palette, commands);
    }
    if let Some(draft) = &view.child_page_draft {
        render_child_page_draft(
            ui.ctx(),
            ws,
            draft,
            view.page_status.as_deref(),
            palette,
            commands,
        );
    }
    render_rename_window(ui, view, commands);
}

fn render_rename_window(ui: &mut egui::Ui, view: &ViewState, commands: &mut Vec<Command>) {
    let Some((_, title)) = &view.page_rename else {
        return;
    };
    let mut value = title.clone();
    let mut open = true;
    egui::Window::new(i18n::t("rename_page"))
        .id(egui::Id::unique("rename_page"))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show(ui.ctx(), |ui| {
            let response = ui.add(
                crate::ui::widgets::text_field(&mut value)
                    .desired_width(320.0)
                    .hint_text(i18n::t("untitled")),
            );
            if response.changed() {
                commands.push(Command::SetPageRenameInput(value.clone()));
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                commands.push(Command::CommitPageRename);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                commands.push(Command::CancelPageRename);
            }
            ui.horizontal(|ui| {
                if ui.button(i18n::t("cancel")).clicked() {
                    commands.push(Command::CancelPageRename);
                }
                if ui.button(i18n::t("save")).clicked() {
                    commands.push(Command::CommitPageRename);
                }
            });
        });
    if !open {
        commands.push(Command::CancelPageRename);
    }
}

fn render_library_table(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let full = ui.available_width();
    let inset = (full * 0.09).min(96.0);
    let body_width = (full - 2.0 * inset).max(1.0);
    ui.horizontal_top(|ui| {
        ui.add_space(inset);
        ui.vertical(|ui| {
            ui.set_width(body_width);
            ui.add_space(crate::ui::constants::SPACE_40);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Library")
                        .font(strong_font(32.0))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary_button_auto("New page", palette)).clicked() {
                        commands.push(Command::NewPage(None));
                    }
                });
            });
            ui.add_space(metrics::SPACE_6);
            ui.label(
                egui::RichText::new("Every page in this workspace")
                    .size(metrics::FONT_ROW)
                    .color(palette.muted),
            );
            ui.add_space(metrics::SPACE_22);
            view.sharing.directory_status.render(
                ui,
                view.sharing.members.is_empty(),
                palette,
                commands,
            );

            super::super::widgets::tab_strip(ui, |ui| {
                use egui_material_icons::icons::*;
                for (tab, icon) in [
                    ("Recents", ICON_SCHEDULE),
                    ("Favorites", ICON_STAR),
                    ("Shared", ICON_GROUP),
                    ("Private", ICON_LOCK),
                ] {
                    if super::super::widgets::tab_button(
                        ui,
                        &tab_label(tab),
                        view.library_tab == tab,
                        Some(icon),
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::SetLibraryTab(tab.to_string()));
                    }
                }
                let more =
                    super::super::widgets::tab_button(ui, &i18n::t("more"), false, None, palette);
                egui::Popup::menu(&more).show(|ui| {
                    for tab in [
                        "AI Meeting Notes",
                        "Agents",
                        "Templates",
                        "Archive",
                        "Trash",
                    ] {
                        if ui.button(tab_label(tab)).clicked() {
                            if tab == "Templates" {
                                commands.push(Command::OpenTemplates);
                            } else {
                                commands.push(Command::SetLibraryTab(tab.to_string()));
                            }
                            ui.close();
                        }
                    }
                });
            });
            ui.add_space(metrics::SECTION_GAP);

            let name_w = body_width * 0.42;
            let created_w = body_width * 0.24;
            let source_w = body_width * 0.20;
            let (columns, _) = ui.allocate_exact_size(egui::vec2(body_width, 28.0), Sense::hover());
            for (start, title) in [
                (0.0, i18n::t("page_name")),
                (name_w, i18n::t("created_by")),
                (name_w + created_w, i18n::t("source")),
                (name_w + created_w + source_w, i18n::t("last_edited_time")),
            ] {
                ui.painter().with_clip_rect(columns).text(
                    egui::pos2(
                        columns.left() + start + metrics::LIBRARY_COLUMN_GAP,
                        columns.center().y,
                    ),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
            }
            ui.separator();

            let pages = pages_for_view(&ws.pages, &view.library_tab, &view.library_shared);
            if pages.is_empty() {
                ui.add_space(metrics::SPACE_20);
                ui.label(
                    egui::RichText::new(i18n::t("no_pages"))
                        .size(metrics::FONT_ROW)
                        .color(palette.muted),
                );
            }
            let expansion_id =
                egui::Id::unique(("library_outline", &ws.settings.id, &view.library_tab));
            let mut expanded = ui
                .ctx()
                .data(|data| data.get_temp::<HashSet<String>>(expansion_id))
                .unwrap_or_default();
            crate::ui::autoscroll::ScrollArea::vertical()
                .id_salt("library_rows")
                .show(ui, |ui| {
                    for row in library_outline(&pages, &expanded) {
                        let page = row.page;
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(body_width, metrics::LIBRARY_ROW_HEIGHT),
                            Sense::click(),
                        );
                        if response.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(metrics::ICON_RADIUS),
                                palette.hover,
                            );
                        }
                        let start = (rect.left() + row.depth as f32 * 18.0)
                            .min((rect.left() + name_w - 68.0).max(rect.left()));
                        let caret = Rect::from_center_size(
                            egui::pos2(start + 12.0, rect.center().y),
                            Vec2::splat(24.0),
                        );
                        if row.has_children {
                            let toggle = ui.interact(
                                caret,
                                ui.scope_id().with((&page.id, "expand")),
                                Sense::click(),
                            );
                            let open = expanded.contains(&page.id);
                            let label = i18n::ui_text(if open {
                                "Collapse subpages"
                            } else {
                                "Expand subpages"
                            });
                            name_navigation_row(&toggle, &label);
                            ui.ctx()
                                .accesskit_node_builder(toggle.id, |node| node.set_expanded(open));
                            super::super::icons::draw_chevron(
                                ui.painter(),
                                caret.shrink(metrics::SPACE_4),
                                open,
                                palette.muted,
                            );
                            if toggle.on_hover_text(label).clicked() && !expanded.remove(&page.id) {
                                expanded.insert(page.id.clone());
                            }
                        }
                        let icon = Rect::from_center_size(
                            egui::pos2(caret.right() + 8.0, rect.center().y),
                            Vec2::splat(metrics::ICON_SIZE),
                        );
                        paint_page_icon(ui.painter(), icon, page, palette);
                        paint_navigation_label(
                            ui,
                            Rect::from_min_max(
                                egui::pos2(icon.right() + metrics::SPACE_6, rect.top()),
                                egui::pos2(rect.left() + name_w, rect.bottom()),
                            ),
                            &page.title,
                            metrics::FONT_ROW,
                            palette,
                        );
                        name_navigation_row(&response, &page.title);
                        let created = Rect::from_min_size(
                            egui::pos2(rect.left() + name_w, rect.top()),
                            egui::vec2(created_w, rect.height()),
                        );
                        paint_library_cell(ui, created, &view.library_owner, palette);
                        let source = Rect::from_min_size(
                            egui::pos2(rect.left() + name_w + created_w, rect.top()),
                            egui::vec2(source_w, rect.height()),
                        );
                        let parent = page
                            .parent
                            .as_deref()
                            .and_then(|id| ws.page(id))
                            .filter(|parent| !parent.trashed && !parent.archived);
                        if let Some(parent) = parent {
                            let link = ui.interact(
                                source,
                                ui.scope_id().with((&page.id, "source")),
                                Sense::click(),
                            );
                            if link.hovered() {
                                ui.painter()
                                    .rect_filled(source.shrink(2.0), 5.0, palette.selected);
                            }
                            paint_page_icon(
                                ui.painter(),
                                Rect::from_center_size(
                                    egui::pos2(
                                        source.left() + metrics::SPACE_12,
                                        source.center().y,
                                    ),
                                    Vec2::splat(metrics::ICON_SIZE),
                                ),
                                parent,
                                palette,
                            );
                            paint_navigation_label(
                                ui,
                                Rect::from_min_max(
                                    egui::pos2(source.left() + metrics::SPACE_24, source.top()),
                                    source.max,
                                ),
                                &parent.title,
                                metrics::FONT_CAPTION,
                                palette,
                            );
                            name_navigation_row(&link, &parent.title);
                            if link.on_hover_text(&parent.title).clicked() {
                                commands.push(Command::SelectPage(parent.id.clone()));
                            }
                        } else {
                            ui.painter().with_clip_rect(source).text(
                                egui::pos2(
                                    source.left() + metrics::LIBRARY_COLUMN_GAP,
                                    source.center().y,
                                ),
                                Align2::LEFT_CENTER,
                                &ws.name,
                                FontId::proportional(metrics::FONT_CAPTION),
                                palette.muted,
                            );
                        }
                        let edited =
                            Rect::from_min_max(egui::pos2(source.right(), rect.top()), rect.max);
                        paint_library_cell(
                            ui,
                            edited,
                            &view.settings.timestamp(&page.updated_at),
                            palette,
                        );
                        ui.painter().hline(
                            rect.x_range(),
                            rect.max.y,
                            Stroke::new(metrics::STROKE_HAIRLINE, palette.border),
                        );
                        response.context_menu(|ui| {
                            let favorite = if page.favorite {
                                i18n::t("remove_from_favorites")
                            } else {
                                i18n::t("add_to_favorites")
                            };
                            if ui.button(favorite).clicked() {
                                commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(
                                    page.id.clone(),
                                )));
                                ui.close();
                            }
                            if ui.button(i18n::t("edit_icon")).clicked() {
                                commands.push(Command::SelectPage(page.id.clone()));
                                commands.push(Command::OpenIconPicker);
                                ui.close();
                            }
                            if ui.button(i18n::t("rename")).clicked() {
                                commands.push(Command::BeginRenamePage(page.id.clone()));
                                ui.close();
                            }
                            if ui.button(i18n::t("open_in_new_tab")).clicked() {
                                commands.push(Command::ActivateNewTab(NewTabChoice::Page(
                                    page.id.clone(),
                                )));
                                ui.close();
                            }
                            if ui.button(i18n::t("open_in_side_peek")).clicked() {
                                commands.push(Command::OpenPeek(page.id.clone()));
                                ui.close();
                            }
                            if ui.button(i18n::t("copy_link")).clicked() {
                                commands.push(Command::CopyPageLink(page.id.clone()));
                                ui.close();
                            }
                            ui.menu_button(i18n::t("move_to"), |ui| {
                                if ui.button(i18n::t("move_to_root")).clicked() {
                                    commands.push(Command::MovePage {
                                        id: page.id.clone(),
                                        parent: None,
                                    });
                                    ui.close();
                                }
                                let forbidden: HashSet<String> =
                                    ws.subtree_ids(&page.id).into_iter().collect();
                                for candidate in ws
                                    .pages
                                    .iter()
                                    .filter(|candidate| !forbidden.contains(&candidate.id))
                                {
                                    if ui.button(&candidate.title).clicked() {
                                        commands.push(Command::MovePage {
                                            id: page.id.clone(),
                                            parent: Some(candidate.id.clone()),
                                        });
                                        ui.close();
                                    }
                                }
                            });
                            if ui.button(i18n::t("move_to_trash")).clicked() {
                                commands.push(Command::DeletePage(page.id.clone()));
                                ui.close();
                            }
                            ui.separator();
                            ui.label(
                                egui::RichText::new(i18n::t("last_edited"))
                                    .size(metrics::FONT_MICRO)
                                    .color(palette.muted),
                            );
                            ui.label(
                                egui::RichText::new(&page.created_by)
                                    .size(metrics::FONT_CAPTION)
                                    .color(palette.text),
                            );
                            ui.label(
                                egui::RichText::new(view.settings.timestamp(&page.updated_at))
                                    .size(metrics::FONT_MICRO)
                                    .color(palette.muted),
                            );
                        });
                        if response.double_clicked() {
                            commands.push(Command::SelectPage(page.id.clone()));
                        } else if response.clicked() {
                            commands.push(Command::OpenPeek(page.id.clone()));
                        }
                    }
                });
            ui.ctx()
                .data_mut(|data| data.insert_temp(expansion_id, expanded));
        });
    });
}

fn paint_library_cell(ui: &egui::Ui, rect: Rect, text: &str, palette: &Palette) {
    let left = rect.left() + metrics::LIBRARY_COLUMN_GAP;
    let galley = egui::WidgetText::from(egui::RichText::new(text).size(metrics::FONT_CAPTION))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - left).max(1.0),
            egui::FontSelection::Default,
        );
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .with_clip_rect(rect)
        .galley(egui::pos2(left, top), galley, palette.muted);
}

fn render_peek_pane(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    pane_width: f32,
) {
    let Some(id) = view.peek_page.clone() else {
        return;
    };
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(
            metrics::SPACE_12 as i8,
            metrics::SPACE_8 as i8,
        ))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if icon_button(ui, metrics::SPACE_24, palette, draw_arrow_right)
                    .on_hover_text(crate::i18n::ui_text("Open full page"))
                    .clicked()
                {
                    commands.push(Command::SetPeekMode(PeekMode::FullPage));
                }
                if icon_button(ui, metrics::SPACE_24, palette, draw_close)
                    .on_hover_text(crate::i18n::ui_text("Close peek"))
                    .clicked()
                {
                    commands.push(Command::ClosePeek);
                }
                if view.peek_mode == PeekMode::Center
                    && let Some(parent) = ws
                        .page(&id)
                        .and_then(|page| page.parent.as_deref())
                        .and_then(|id| ws.page(id))
                {
                    ui.add_sized(
                        [ui.available_width().min(190.0), metrics::SPACE_24],
                        egui::Label::new(&parent.title).truncate(),
                    )
                    .on_hover_text(&parent.title);
                }
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        metrics::SPACE_24,
                        palette,
                        favorite_glyph(ws.page(&id).is_some_and(|page| page.favorite)),
                    )
                    .on_hover_text(crate::i18n::ui_text("Favorite"))
                    .clicked()
                    {
                        commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(id.clone())));
                    }
                    if icon_button(ui, metrics::SPACE_24, palette, draw_link)
                        .on_hover_text(crate::i18n::ui_text("Copy link"))
                        .clicked()
                    {
                        commands.push(Command::CopyPageLink(id.clone()));
                    }
                    crate::ui::widgets::select_popup(
                        ui,
                        &i18n::ui_text("Switch peek mode"),
                        None,
                        palette,
                        |ui| {
                            for mode in [
                                PeekMode::Side,
                                PeekMode::Center,
                                PeekMode::FullPage,
                                PeekMode::NewTab,
                            ] {
                                if crate::ui::widgets::select_option(
                                    ui,
                                    &i18n::ui_text(mode.label()),
                                    view.peek_mode == mode,
                                    palette,
                                ) {
                                    commands.push(Command::SetPeekMode(mode));
                                }
                            }
                        },
                    );
                });
            })
        });
    ui.separator();
    let mut peek_view = view.clone();
    peek_view.current_page = id;
    peek_view.settings.appearance = ws
        .page(&peek_view.current_page)
        .map_or_default(|page| page.appearance);
    peek_view.peek_page = None;
    let width = (pane_width - 48.0).max(1.0);
    crate::ui::autoscroll::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(pane_width);
            let cover = ws.page(&peek_view.current_page).and_then(|page| {
                crate::ui::cover::render_cover(ui, page, &ws.settings.id, palette, commands)
            });
            super::content::render_page(ui, ws, &peek_view, width, 24.0, cover, palette, commands);
        });
}

fn render_center_peek(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let viewport = ui.ctx().viewport_rect();
    let width = (viewport.width() - 48.0).clamp(220.0, 720.0);
    let height = (viewport.height() - 96.0).clamp(200.0, 650.0);
    let modal = egui::Modal::new(egui::Id::unique("center_peek")).show(ui.ctx(), |ui| {
        ui.set_width(width);
        ui.set_height(height);
        if let Some(page) = view.peek_page.as_deref().and_then(|id| ws.page(id))
            && page.title == "Untitled"
        {
            let first = egui::Id::unique(("center_title_focused", &page.id));
            ui.data_mut(|data| {
                if data.get_temp::<bool>(first).is_none() && !ui.is_sizing_pass() {
                    data.insert_temp(first, true);
                    data.insert_temp(egui::Id::unique("focus_center_title"), page.id.clone());
                }
            });
        }
        render_peek_pane(ui, ws, view, palette, commands, width);
    });
    if modal.should_close() {
        commands.push(Command::ClosePeek);
    }
}

fn render_child_page_draft(
    ctx: &egui::Context,
    ws: &Workspace,
    draft: &crate::ui::app::ChildPageDraft,
    error: Option<&str>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::ui::widgets::{ButtonStyle, action_button, input_field};

    let title_key = egui::Id::unique("child_page_title");
    let focus_key = egui::Id::unique("child_page_focus");
    let mut title: String = ctx
        .data(|data| data.get_temp(title_key))
        .unwrap_or_default();
    let modal = egui::Modal::new(egui::Id::unique("child_page_draft")).show(ctx, |ui| {
        ui.set_width((ctx.viewport_rect().width() - 48.0).clamp(220.0, 460.0));
        ui.heading(i18n::ui_text("New subpage"));
        if let Some(parent) = ws.page(&draft.parent) {
            ui.weak(&parent.title);
        }
        ui.add_space(metrics::SPACE_12);
        ui.add_enabled_ui(!draft.creating, |ui| {
            let response = input_field(
                ui,
                &mut title,
                &i18n::ui_text("Page name"),
                ui.available_width(),
                false,
                180,
                palette,
            );
            if !ui.is_sizing_pass() && ui.data(|data| data.get_temp::<bool>(focus_key)).is_none() {
                response.request_focus();
                ui.data_mut(|data| data.insert_temp(focus_key, true));
            }
            ui.add_space(metrics::SPACE_12);
            ui.horizontal(|ui| {
                let create = action_button(
                    ui,
                    &i18n::ui_text("Create page"),
                    ButtonStyle::Primary,
                    None,
                    palette,
                );
                if create.clicked()
                    || (response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                {
                    commands.push(Command::ConfirmSidebarChild(title.clone()));
                }
                if action_button(
                    ui,
                    &i18n::ui_text("Cancel"),
                    ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::CancelSidebarChild);
                }
            });
        });
        if let Some(error) = error {
            ui.colored_label(palette.danger, error);
        }
    });
    ctx.data_mut(|data| data.insert_temp(title_key, title));
    if !draft.creating && modal.should_close() {
        commands.push(Command::CancelSidebarChild);
    }
}
