//! Settings window: navigation rail, search filtering and page routing.

use crate::i18n;
use crate::model::Workspace;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::super::account::paint_avatar;
use super::super::commands::Command;
use super::super::icons::{
    draw_glyph_centered, draw_help, draw_inbox, draw_link, draw_note, draw_notifications,
    draw_page, draw_person, draw_search, draw_settings, draw_tune,
};
use super::super::palette::{Palette, strong_font};
use super::super::settings_search::{rows_for, section_matches, settings_matches, visible_rows};
use super::super::view::{AiView, ViewState};
use super::super::widgets::section_label;
use super::settings_pages::{
    render_account, render_account_confirmation, render_ai_settings, render_dictionaries,
    render_dictionary_dialog, render_e2ee_settings, render_import, render_notifications,
    render_offline_settings, render_people_dialog, render_people_settings, render_preferences,
    render_server_settings, render_workspace_settings,
};

use crate::ui::constants::{
    DIALOG_INSET, DIALOG_RADIUS, FONT_CLOSE, FONT_ROW, FONT_TITLE, ICON_SIZE, RADIUS_PILL,
    ROW_HEIGHT, ROW_RADIUS, SETTINGS_CLOSE_INSET, SETTINGS_CLOSE_SIZE, SETTINGS_CONTENT_MIN_WIDTH,
    SETTINGS_CONTENT_PADDING, SETTINGS_MAX_HEIGHT, SETTINGS_MAX_WIDTH, SETTINGS_MIN_HEIGHT,
    SETTINGS_MIN_WIDTH, SETTINGS_NAV_GAP, SETTINGS_NAV_ICON_INSET, SETTINGS_NAV_LABEL_INSET,
    SETTINGS_PADDING, SETTINGS_RAIL_PADDING_Y, SETTINGS_RAIL_WIDTH, SETTINGS_SEARCH_HEIGHT,
    SETTINGS_SEARCH_ICON_INSET, SETTINGS_SEARCH_TEXT_INSET, SETTINGS_SEARCH_WIDTH,
    SIDEBAR_CONTENT_PADDING, SPACE_4, SPACE_8, SPACE_26, SPACE_120, STROKE_HAIRLINE,
};

/// A settings navigation row with a leading glyph, as in the reference
/// pictures (preferences window layout).
pub(super) fn nav_item(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let width = ui.available_width().max(SPACE_120);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    let fill = if selected {
        palette.selected
    } else if response.hovered() {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), fill);
    }
    let icon_rect = Rect::from_min_size(
        rect.min + Vec2::new(SETTINGS_NAV_ICON_INSET, SPACE_8),
        Vec2::splat(ICON_SIZE),
    );
    draw(ui.painter(), icon_rect, palette.muted);
    let color = if selected {
        palette.text
    } else {
        palette.muted
    };
    let galley = egui::WidgetText::from(egui::RichText::new(label).size(FONT_ROW)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width - SETTINGS_NAV_LABEL_INSET - SPACE_8,
        egui::FontSelection::Default,
    );
    let origin = Pos2::new(
        rect.left() + SETTINGS_NAV_LABEL_INSET,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(origin, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Tab, response.enabled(), label));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_selected(selected));
    response.on_hover_text(label)
}

/// Pick the Material glyph for a settings section (spec-164).
fn settings_icon(label: &str) -> fn(&egui::Painter, Rect, Color32) {
    match label {
        "Local workspace" | "People" => draw_person,
        "Preferences" => draw_tune,
        "General" => draw_settings,
        "Notifications" => draw_notifications,
        "Requests" => draw_inbox,
        "Sidebar" => crate::ui::icons::draw_panel,
        "Import" | "Offline" => draw_note,
        "AI assistant" | "Dictionaries" => draw_help,
        "Connections" | "Automation" | "Server" => draw_link,
        _ => draw_page,
    }
}

fn settings_label(label: &str) -> String {
    match label {
        "Local workspace" => i18n::t("local_workspace"),
        "Preferences" => i18n::t("preferences"),
        "General" => i18n::t("general"),
        "People" => i18n::t("people"),
        "Analytics" => i18n::t("analytics"),
        "AI assistant" => i18n::t("ai_assistant"),
        "Offline" => i18n::t("offline"),
        _ => i18n::ui_text(label),
    }
}

/// One settings-nav entry that selects the page shown on the right.
fn settings_nav(
    ui: &mut egui::Ui,
    view: &ViewState,
    label: &str,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let selected = view.settings.page == label;
    let profile = view
        .settings
        .account
        .profile
        .as_ref()
        .filter(|_| label == "Account");
    let title = profile
        .map(|profile| profile.name.clone())
        .unwrap_or_else(|| settings_label(label));
    if nav_item(ui, &title, selected, palette, |painter, rect, color| {
        if label == "Account" {
            paint_avatar(&view.settings.account, painter, rect, &title, palette);
        } else {
            settings_icon(label)(painter, rect, color);
        }
    })
    .clicked()
    {
        commands.push(Command::SetSettingsPage(label.to_string()));
    }
}

// ---- Settings --------------------------------------------------------------

/// One settings-rail entry: the section label and the searchable description.
/// Keeping the list here means the rail and the search filter never disagree
/// (DRY, spec-015).
pub(super) const SETTINGS_NAV: &[(&str, &[(&str, &str)])] = &[
    (
        "Account",
        &[
            ("Account", "Profile, support, devices and user ID"),
            (
                "Preferences",
                "Appearance, input options, language and time",
            ),
            ("Notifications", "Inbox and notification preferences"),
            ("Server", "Self-hosted server, login and session"),
        ],
    ),
    (
        "Workspace",
        &[
            ("General", "Workspace identity, members and data"),
            (
                "Encryption",
                "End-to-end encryption, workspace lock and recovery",
            ),
            ("Requests", "Workspace access requests"),
            ("People", "Manage who can access this workspace"),
            ("Sidebar", "Workspace shortcuts and navigation"),
            ("Import", "Import pages and data"),
        ],
    ),
    (
        "Features",
        &[
            ("AI assistant", "Connect to a local or self-hosted model"),
            (
                "Dictionaries",
                "Add, edit, or remove local spellchecker dictionaries",
            ),
            ("Meeting notes", "Meeting notes and transcripts"),
            ("Connections", "Connected services"),
            ("Automation", "Workspace automation"),
            ("Offline", "Available offline pages"),
        ],
    ),
];

/// The first settings section whose title or description matches the query.
fn first_settings_match(query: &str) -> Option<&'static str> {
    SETTINGS_NAV
        .iter()
        .flat_map(|(_, items)| items.iter())
        .find(|(label, description)| section_matches(query, label, description))
        .map(|(label, _)| *label)
}

/// The searchable description of a section, used to keep the content pane in
/// sync with the filtered rail.
fn settings_description(label: &str) -> &'static str {
    SETTINGS_NAV
        .iter()
        .flat_map(|(_, items)| items.iter())
        .find(|(item, _)| *item == label)
        .map(|(_, description)| *description)
        .unwrap_or("")
}

fn page_label(page: &str) -> String {
    settings_label(page)
}

pub(crate) fn render_settings(
    ctx: &egui::Context,
    ws: &mut Workspace,
    view: &ViewState,
    credentials: &mut crate::ui::app::ServerCredentials,
    ai: &AiView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let popup_was_open = egui::Popup::is_any_open(ctx);
    let screen = ctx.viewport_rect();
    let size = Vec2::new(
        (screen.width() - 2.0 * DIALOG_INSET).clamp(SETTINGS_MIN_WIDTH, SETTINGS_MAX_WIDTH),
        (screen.height() - 2.0 * DIALOG_INSET).clamp(SETTINGS_MIN_HEIGHT, SETTINGS_MAX_HEIGHT),
    );
    let resp = egui::Window::new("settings")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(DIALOG_RADIUS))
                .stroke(Stroke::new(STROKE_HAIRLINE, palette.border)),
        )
        .show(ctx, |ui| {
            let whole = ui.max_rect();
            // Two-column layout: a dimmed navigation rail and the content pane.
            ui.painter().rect_filled(
                Rect::from_min_size(whole.min, Vec2::new(SETTINGS_RAIL_WIDTH, whole.height())),
                CornerRadius {
                    nw: DIALOG_RADIUS,
                    sw: DIALOG_RADIUS,
                    ne: 0,
                    se: 0,
                },
                palette.sidebar,
            );
            ui.painter().vline(
                whole.min.x + SETTINGS_RAIL_WIDTH,
                whole.y_range(),
                Stroke::new(STROKE_HAIRLINE, palette.border),
            );

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Left navigation column. Mail & Calendar is intentionally not
                // implemented, so it is not offered in the rail.
                ui.allocate_ui_with_layout(
                    Vec2::new(SETTINGS_RAIL_WIDTH, whole.height()),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(SETTINGS_RAIL_WIDTH);
                        ui.set_min_height(whole.height());
                        ui.spacing_mut().scroll.fade.strength = 0.0;
                        ui.add_space(SETTINGS_RAIL_PADDING_Y);
                        // Search is fixed; only the navigation list scrolls.
                        ui.horizontal(|ui| {
                            ui.add_space(SIDEBAR_CONTENT_PADDING);
                            let (search, _) = ui.allocate_exact_size(
                                Vec2::new(SETTINGS_SEARCH_WIDTH, SETTINGS_SEARCH_HEIGHT),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                search,
                                CornerRadius::same(ROW_RADIUS),
                                palette.hover,
                            );
                            draw_search(
                                ui.painter(),
                                Rect::from_min_size(
                                    search.min + Vec2::new(SETTINGS_SEARCH_ICON_INSET, SPACE_8),
                                    Vec2::splat(ICON_SIZE),
                                ),
                                palette.muted,
                            );
                            let mut query = view.settings.query.clone();
                            if query.is_empty() {
                                ui.painter().text(
                                    Pos2::new(search.min.x + SETTINGS_SEARCH_TEXT_INSET, search.center().y),
                                    Align2::LEFT_CENTER,
                                    i18n::ui_text("Search settings"),
                                    FontId::proportional(FONT_ROW),
                                    palette.muted,
                                );
                            }
                            let edit = ui.put(
                                Rect::from_min_size(
                                    search.min + Vec2::new(SETTINGS_SEARCH_TEXT_INSET, 0.0),
                                    Vec2::new(SETTINGS_SEARCH_WIDTH - SETTINGS_SEARCH_TEXT_INSET - SETTINGS_SEARCH_ICON_INSET, SETTINGS_SEARCH_HEIGHT),
                                ),
                                crate::ui::widgets::text_field(&mut query)
                                    .frame(egui::Frame::NONE)
                                    .margin(egui::Margin::symmetric(SPACE_4 as i8, SPACE_4 as i8))
                                    .align(egui::Align2::LEFT_CENTER)
                                    .text_color(palette.text),
                            );
                            if edit.changed() {
                                if !query.trim().is_empty()
                                    && let Some(first) = first_settings_match(&query)
                                {
                                    commands.push(Command::SetSettingsPage(first.to_string()));
                                }
                                commands.push(Command::SetSettingsQuery(query));
                            }
                        });
                        ui.add_space(SETTINGS_NAV_GAP);
                        let rail_height = ui.available_height().max(SPACE_120);
                        crate::ui::autoscroll::ScrollArea::vertical()
                            .id_salt("settings_rail_scroll")
                            .max_height(rail_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_min_height(rail_height);
                                egui::Frame::NONE
                                    .inner_margin(egui::Margin::symmetric(SIDEBAR_CONTENT_PADDING as i8, 0))
                                    .show(ui, |ui| {
                                        ui.set_width(SETTINGS_SEARCH_WIDTH);
                                        for (section, items) in SETTINGS_NAV {
                                            let visible: Vec<_> = items
                                                .iter()
                                                .filter(|(label, description)| {
                                                    section_matches(
                                                        &view.settings.query,
                                                        label,
                                                        description,
                                                    )
                                                })
                                                .collect();
                                            if visible.is_empty() {
                                                continue;
                                            }
                                            section_label(ui, &i18n::ui_text(section), palette);
                                            for (label, _) in visible {
                                                settings_nav(
                                                    ui, view, label, palette, commands,
                                                );
                                            }
                                            ui.add_space(SETTINGS_NAV_GAP);
                                        }
                                        ui.add_space(SETTINGS_RAIL_PADDING_Y);
                                    });
                            });
                    },
                );

                // Right content column spans from the rail to the dialog's
                // right border; the scrollbar sits on that border and the
                // frame supplies the internal content padding (spec-069).
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(SETTINGS_CONTENT_MIN_WIDTH));
                    let content_height = ui.available_height().max(SPACE_120);
                    crate::ui::autoscroll::ScrollArea::vertical()
                        .id_salt(("settings_content", &view.settings.page))
                        .max_height(content_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(SETTINGS_CONTENT_PADDING);
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::symmetric(SETTINGS_CONTENT_PADDING as i8, 0))
                                .show(ui, |ui| {
                            let page = view.settings.page.as_str();
                            let subtitle = if page == "Preferences" {
                                "Choose how you want the app to look and behave"
                            } else if page == "Account" {
                                "Manage your profile and active sessions"
                            } else if page == "Notifications" {
                                "Choose how to receive workspace activity"
                            } else if page == "Sidebar" {
                                "Choose which workspace tools appear in the sidebar."
                            } else if page == "AI assistant" {
                                "Connect to a local or self-hosted model"
                            } else {
                                "Manage this section of your workspace"
                            };
                            ui.label(
                                egui::RichText::new(page_label(page))
                                    .font(strong_font(FONT_TITLE))
                                    .color(palette.text),
                            );
                            ui.add_space(SPACE_4);
                            ui.label(
                                egui::RichText::new(i18n::ui_text(subtitle))
                                    .size(FONT_ROW)
                                    .color(palette.muted),
                            );
                            ui.add_space(SPACE_26);
                            let query = view.settings.query.trim();
                            let catalog = rows_for(page);
                            let rows = visible_rows(page, query);
                            let matches = if catalog.is_empty() {
                                settings_matches(query, page, settings_description(page))
                            } else {
                                !rows.is_empty()
                            };
                            if !query.is_empty() && !matches {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "No settings match “{query}”. Try a different word."
                                    ))
                                    .size(FONT_ROW)
                                    .color(palette.muted),
                                );
                            } else {
                                match page {
                                    "Account" => render_account(ui, &view.settings.account, palette, commands, &rows),
                                    "Notifications" => render_notifications(ui, &view.settings, &ws.settings, palette, commands, &rows),
                                    "AI assistant" => render_ai_settings(
                                        ui,
                                        ai,
                                        palette,
                                        commands,
                                        &rows,
                                    ),
                                    "Preferences" => render_preferences(
                                        ui,
                                        &view.settings,
                                        &view.server,
                                        palette,
                                        commands,
                                        &rows,
                                    ),
                                    "Dictionaries" => render_dictionaries(ui, &view.settings, palette, commands),
                                    "General" | "Sidebar" => render_workspace_settings(
                                        ui,
                                        ws,
                                        view,
                                        palette,
                                        commands,
                                        &rows,
                                    ),
                                    "Encryption" => render_e2ee_settings(
                                        ui,
                                        ws,
                                        view,
                                        palette,
                                        commands,
                                        &rows,
                                    ),
                                    "Import" => render_import(ui, &view.settings, palette, commands),
                                    "Offline" => {
                                        render_offline_settings(ui, ws, &view.settings, palette, &rows)
                                    }
                                    "People" => render_people_settings(
                                        ui,
                                        ws,
                                        view,
                                        palette,
                                        commands,
                                        &rows,
                                    ),
                                    "Server" => {
                                        render_server_settings(ui, &view.server, credentials, palette, commands)
                                    }
                                    _ => {
                                        ui.label(
                                            egui::RichText::new(
                                                "Not available in this version. This section is reserved for a future update.",
                                            )
                                            .size(FONT_ROW)
                                            .color(palette.muted),
                                        );
                                    }
                                }
                            }
                            ui.add_space(SETTINGS_CONTENT_PADDING);
                                });
                        });
                });
            });

            // The close "×" is a fixed control in the top-right corner of the
            // preferences window shown in the supplied reference pictures,
            // NOT a button on the heading row. It stays put while content
            // scrolls, and sits in a subtle rounded hover well.
            // The close "x" lives in a foreground layer so scrolling content
            // can never paint over it (spec-069).
            let close_pos = Pos2::new(
                whole.right() - SETTINGS_PADDING - SETTINGS_CLOSE_INSET,
                whole.top() + SETTINGS_PADDING,
            );
            egui::Area::new(egui::Id::unique("settings_close"))
                .order(egui::Order::Foreground)
                .fixed_pos(close_pos)
                .show(ctx, |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(SETTINGS_CLOSE_SIZE), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(RADIUS_PILL),
                            palette.hover,
                        );
                    }
                    draw_glyph_centered(
                        ui.painter(),
                        rect,
                        "×",
                        FONT_CLOSE,
                        palette.muted,
                    );
                    if response.clicked() {
                        commands.push(Command::CloseSettings);
                    }
                });
        });
    if view.settings.account.confirm_open {
        render_account_confirmation(ctx, &view.settings.account, &ws.name, palette, commands);
    } else if let Some(draft) = &view.settings.dictionary_draft {
        render_dictionary_dialog(ctx, draft, palette, commands);
    } else if view.settings.people.dialog.is_some() {
        render_people_dialog(ctx, view, palette, commands);
    } else if let Some(inner) = resp
        && view.sidebar_menu.is_none()
        && ctx.input(|i| i.pointer.any_click())
        && !popup_was_open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| !inner.response.rect.contains(p))
        })
    {
        commands.push(Command::CloseSettings);
    }
}
