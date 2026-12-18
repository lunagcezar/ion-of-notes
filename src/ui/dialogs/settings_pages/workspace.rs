//! Workspace identity, policies and local lifecycle.

use crate::model::{Workspace, normalize_email_domain};
use crate::ui::commands::{Command, SidebarCmd};
use crate::ui::icons::{draw_error, draw_material_icon};
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::view::ViewState;
use crate::ui::widgets::popover_frame;
use egui_material_icons::icons::ICON_CONTENT_COPY;

use super::controls::{setting_row, setting_switch};
use super::section_heading;

pub(in crate::ui::dialogs) fn render_workspace_settings(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    let sidebar = view.settings.page == "Sidebar";
    if sidebar {
        render_sidebar_presets(ui, ws, view, palette, commands);
        return;
    }
    let mut section = "";
    for row in rows {
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        match row.id {
            "workspace_name" => {
                let id = ui.scope_id().with("workspace_name");
                let mut draft = temporary_text(ui, id, &ws.name);
                let response = ui.add(
                    crate::ui::widgets::text_field(&mut draft)
                        .desired_width(crate::ui::constants::SETTINGS_FIELD_WIDTH)
                        .char_limit(65),
                );
                if response.changed() {
                    remember_text(ui, id, draft.clone());
                    if !draft.trim().is_empty() {
                        ws.name = draft.trim().to_owned();
                    }
                }
                if response.lost_focus() {
                    ui.ctx().data_mut(|data| data.remove_temp::<String>(id));
                }
                ui.add_space(crate::ui::constants::SPACE_14);
            }
            "icon" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    if let Some(icon) = crate::ui::dialogs::workspace::workspace_icon_picker(
                        ui,
                        &ws.name,
                        &ws.settings.icon,
                        None,
                        palette,
                        || commands.push(Command::PickWorkspaceIcon { dialog: false }),
                    ) {
                        ws.settings.icon = icon;
                    }
                });
            }
            "landing_page" => landing_picker(ui, ws, row, palette, commands),
            "allowed_domains" => domains(ui, ws, row, palette),
            "sidebar_options" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Manage sidebar"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::SetSettingsPage("Sidebar".to_string()));
                    }
                });
            }
            "data_export" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Export content…"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::ExportWorkspace);
                    }
                });
            }
            "danger_zone" => deletion(ui, ws, view, row, palette, commands),
            "workspace_id" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    let (rect, copy) =
                        ui.allocate_exact_size(egui::Vec2::splat(23.0), egui::Sense::click());
                    let copy = copy.on_hover_text("Copy workspace ID");
                    draw_material_icon(ui.painter(), rect, ICON_CONTENT_COPY, palette.text);
                    if copy.clicked() {
                        ui.ctx().copy_text(ws.settings.id.clone());
                    }
                    ui.add(egui::Label::new(&ws.settings.id).truncate())
                        .on_hover_text(&ws.settings.id);
                });
            }
            _ => {
                let value = match row.id {
                    "workspace_digest" => &mut ws.settings.allow_workspace_digest,
                    "allow_page_update_digest" => &mut ws.settings.allow_page_update_digest,
                    "people_directory" => &mut ws.settings.people_directory,
                    "recent_activity" => &mut ws.settings.recent_activity,
                    "hover_cards" => &mut ws.settings.hover_cards,
                    _ => continue,
                };
                if setting_row(ui, row.title, row.description, palette, |ui| {
                    setting_switch(ui, row, *value, palette)
                }) {
                    *value = !*value;
                }
            }
        }
    }
    if let Some(status) = &view.settings.status {
        ui.colored_label(palette.muted, status);
    }
}

fn landing_picker(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    row: &SettingsRow,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    setting_row(ui, row.title, row.description, palette, |ui| {
        let selected_id = ws.settings.landing_page.clone();
        let current = selected_id.as_deref();
        let select_page = crate::i18n::ui_text("Select page");
        let title = current
            .and_then(|id| ws.page(id))
            .filter(|page| !page.trashed && !page.archived)
            .map_or(select_page.as_str(), |page| &page.title);
        let button = super::super::super::widgets::dropdown_button(ui, title, None, palette);
        let id = button.id.with("filter");
        if button.clicked() {
            remember_text(ui, id, String::new());
        }
        super::super::super::widgets::menu_popup(&button, palette)
            .align(egui::RectAlign::BOTTOM_END)
            .show(|ui| {
                ui.set_width(crate::ui::constants::LANDING_PAGE_MENU_WIDTH);
                let mut query = temporary_text(ui, id, "");
                let search = super::super::super::widgets::input_field(
                    ui,
                    &mut query,
                    &crate::i18n::ui_text("Filter pages…"),
                    ui.available_width(),
                    false,
                    usize::MAX,
                    palette,
                );
                ui.add_space(crate::ui::constants::SPACE_6);
                if button.clicked() {
                    search.request_focus();
                }
                remember_text(ui, id, query.clone());
                let term = query.trim().to_lowercase();
                let mut selected = None;
                crate::ui::autoscroll::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for page in ws
                            .pages
                            .iter()
                            .filter(|page| !page.archived && !page.trashed)
                        {
                            let mut ancestors = ws.breadcrumbs(&page.id);
                            ancestors.pop();
                            let path = std::iter::once(ws.name.as_str())
                                .chain(ancestors.iter().map(String::as_str))
                                .collect::<Vec<_>>()
                                .join(" / ");
                            if !page.title.to_lowercase().contains(&term)
                                && !path.to_lowercase().contains(&term)
                            {
                                continue;
                            }
                            let mut label = egui::text::LayoutJob::default();
                            label.append(
                                &page.title,
                                0.0,
                                egui::TextFormat::simple(
                                    egui::FontId::proportional(crate::ui::constants::FONT_ROW),
                                    palette.text,
                                ),
                            );
                            label.append(
                                &format!("\n{path}"),
                                0.0,
                                egui::TextFormat::simple(
                                    egui::FontId::proportional(crate::ui::constants::FONT_MICRO),
                                    palette.muted,
                                ),
                            );
                            if ui
                                .add(
                                    egui::Button::selectable(current == Some(&page.id), label)
                                        .min_size(egui::vec2(ui.available_width(), 36.0)),
                                )
                                .clicked()
                            {
                                selected = Some(page.id.clone());
                            }
                        }
                    });
                ui.separator();
                if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Create landing page"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::CreateLandingPage);
                    ui.close();
                }
                if current.is_some()
                    && crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Clear selection"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                {
                    ws.settings.landing_page = None;
                    ui.close();
                }
                if let Some(id) = selected {
                    ws.settings.landing_page = Some(id);
                    ui.close();
                }
            });
    });
}

fn domains(ui: &mut egui::Ui, ws: &mut Workspace, row: &SettingsRow, palette: &Palette) {
    setting_row(ui, row.title, row.description, palette, |ui| {
        let id = ui.scope_id().with("allowed_domains");
        let mut draft = temporary_text(ui, id, "");
        let normalized = normalize_email_domain(&draft);
        let add = ui
            .add_enabled(normalized.is_some(), egui::Button::new("Add"))
            .clicked();
        let field = ui.add(
            crate::ui::widgets::text_field(&mut draft)
                .hint_text("example.com")
                .desired_width((ui.available_width() - 8.0).max(20.0)),
        );
        let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if (add || enter)
            && let Some(domain) = normalize_email_domain(&draft)
        {
            if !ws
                .settings
                .allowed_domains
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&domain))
            {
                ws.settings.allowed_domains.push(domain);
            }
            draft.clear();
        }
        remember_text(ui, id, draft);
    });
    let mut remove = None;
    for (index, value) in ws.settings.allowed_domains.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.monospace(value);
            if ui.small_button("Remove").clicked() {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        ws.settings.allowed_domains.remove(index);
    }
}

fn deletion(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    row: &SettingsRow,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let id = egui::Id::unique(("delete_workspace", &ws.settings.id));
    let description = if view.server.connected {
        "Workspace deletion on a self-hosted server is managed by the server operator."
    } else if view.workspaces.len() <= 1 {
        "Keep at least one local workspace on this device."
    } else {
        row.description
    };
    let enabled = !view.server.connected
        && view.workspaces.len() > 1
        && view
            .workspaces
            .iter()
            .any(|workspace| workspace.id == ws.settings.id);
    let open = setting_row(ui, row.title, description, palette, |ui| {
        ui.add_enabled(
            enabled,
            egui::Button::new(egui::RichText::new("Delete workspace…").color(palette.danger)),
        )
        .clicked()
    });
    let mut draft = if open {
        Some(String::new())
    } else {
        ui.ctx().data(|data| data.get_temp::<String>(id))
    };
    let ctx = ui.ctx().clone();
    if enabled && let Some(text) = &mut draft {
        let modal = egui::Modal::new(id)
            .frame(popover_frame(palette))
            .show(&ctx, |ui| {
                ui.set_width(340.0_f32.min(ctx.viewport_rect().width() - 28.0));
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
                draw_error(ui.painter(), rect, palette.danger);
                ui.heading("Delete this workspace?");
                ui.label("This removes its pages and settings from the local workspace catalog.");
                ui.label(format!("Type {} to confirm.", ws.name));
                let response =
                    ui.add(crate::ui::widgets::text_field(text).desired_width(f32::INFINITY));
                if open {
                    response.request_focus();
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            text == &ws.name,
                            egui::Button::new(
                                egui::RichText::new("Delete workspace").color(palette.danger),
                            ),
                        )
                        .clicked()
                    {
                        commands.push(Command::DeleteWorkspace(
                            ws.settings.id.clone(),
                            text.clone(),
                        ));
                        return true;
                    }
                    crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Cancel"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                })
                .inner
            });
        if modal.inner || modal.should_close() {
            draft = None;
        }
    }
    if let Some(draft) = draft {
        remember_text(ui, id, draft);
    } else {
        ctx.data_mut(|data| data.remove_temp::<String>(id));
    }
}

fn temporary_text(ui: &egui::Ui, id: egui::Id, initial: &str) -> String {
    ui.ctx()
        .data(|data| data.get_temp(id).unwrap_or_else(|| initial.to_owned()))
}

fn remember_text(ui: &egui::Ui, id: egui::Id, value: String) {
    ui.ctx().data_mut(|data| data.insert_temp(id, value));
}

fn render_sidebar_presets(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::ui_text;
    use crate::ui::constants::{SPACE_8, SPACE_12, SPACE_24};
    use crate::ui::render::{render_sidebar_customize, sidebar_tab_icon};
    use crate::ui::widgets::{ButtonStyle, action_button, input_field, select_option};
    use egui_material_icons::icons::{ICON_ADD, ICON_HOME};

    let owner = view.settings.roster_role == Some(crate::collab::Role::Owner);
    let draft = view.sidebar_preset.as_ref();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(ui_text("Tab presets")).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if owner
                && action_button(
                    ui,
                    &ui_text("New tab"),
                    ButtonStyle::Primary,
                    Some(ICON_ADD),
                    palette,
                )
                .clicked()
            {
                commands.push(Command::Sidebar(SidebarCmd::EditPreset(None)));
            }
        });
    });
    ui.add_space(SPACE_8);
    ui.separator();
    ui.add_space(SPACE_24);
    ui.scope(|ui| {
        let spacing_x = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = crate::ui::constants::SETTINGS_SIDEBAR_PREVIEW_GAP;
        ui.columns(2, |columns| {
            for column in columns.iter_mut() {
                column.spacing_mut().item_spacing.x = spacing_x;
            }
            let [catalog, preview] = columns else {
                unreachable!()
            };
            catalog.spacing_mut().item_spacing.y = SPACE_12;
            for is_default in [true, false] {
                catalog.weak(ui_text(if is_default {
                    "Default tabs"
                } else {
                    "Optional tabs"
                }));
                if is_default {
                    catalog.horizontal(|ui| {
                        if action_button(
                            ui,
                            &ui_text("Home"),
                            ButtonStyle::Tab(draft.is_none()),
                            Some(ICON_HOME),
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::Sidebar(SidebarCmd::DiscardPreset));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            preset_classification(ui, palette, true, false, None);
                        });
                    });
                }
                for preset in ws
                    .settings
                    .sidebar_presets
                    .iter()
                    .filter(|preset| preset.is_default == is_default)
                {
                    let Some(tab) = preset.tab() else {
                        continue;
                    };
                    catalog.push_id(&preset.id, |ui| {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2((ui.available_width() - 142.0).max(44.0), 30.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if action_button(
                                        ui,
                                        &tab.title,
                                        ButtonStyle::Tab(
                                            draft.is_some_and(|current| current.id == preset.id),
                                        ),
                                        Some(sidebar_tab_icon(tab)),
                                        palette,
                                    )
                                    .on_hover_text(&tab.title)
                                    .clicked()
                                    {
                                        commands.push(Command::Sidebar(SidebarCmd::EditPreset(
                                            Some(preset.id.clone()),
                                        )));
                                    }
                                },
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if owner {
                                        let more = action_button(
                                            ui,
                                            "",
                                            ButtonStyle::Small,
                                            Some(egui_material_icons::icons::ICON_MORE_HORIZ),
                                            palette,
                                        )
                                        .on_hover_text(ui_text("More"));
                                        crate::ui::widgets::menu_popup(&more, palette).show(|ui| {
                                            if select_option(
                                                ui,
                                                &ui_text("Delete preset"),
                                                false,
                                                palette,
                                            ) {
                                                commands.push(Command::Sidebar(
                                                    SidebarCmd::DeletePreset(preset.id.clone()),
                                                ));
                                            }
                                        });
                                    }
                                    if let Some(default) =
                                        preset_classification(ui, palette, is_default, owner, None)
                                    {
                                        commands.push(Command::Sidebar(
                                            SidebarCmd::PublishedPresetDefault(
                                                preset.id.clone(),
                                                default,
                                            ),
                                        ));
                                    }
                                },
                            );
                        });
                    });
                }
                catalog.add_space(SPACE_12);
            }

            egui::Frame::new()
                .fill(palette.sidebar)
                .corner_radius(8.0)
                .inner_margin(12.0)
                .show(preview, |ui| {
                    ui.set_width(ui.available_width());
                    let Some(preset) = draft.filter(|preset| preset.tab().is_some()) else {
                        ui.strong(ui_text("Home"));
                        ui.weak(ui_text("Built-in · Default"));
                        ui.add_space(SPACE_8);
                        let mut layout = crate::model::SidebarLayout::default();
                        layout.initialize_shortcuts();
                        ui.add_enabled_ui(false, |ui| {
                            render_sidebar_customize(
                                ui,
                                ws,
                                &layout,
                                palette,
                                commands,
                                ui.available_width(),
                            );
                        });
                        return;
                    };
                    let Some(tab) = preset.tab() else {
                        return;
                    };
                    ui.push_id(("sidebar_preset_editor", &preset.id), |ui| {
                        ui.add_enabled_ui(owner, |ui| {
                            let new_preset = !ws
                                .settings
                                .sidebar_presets
                                .iter()
                                .any(|saved| saved.id == preset.id);
                            crate::ui::widgets::button_group_row(ui, |ui| {
                                if let Some(icon) =
                                    crate::ui::render::sidebar_icon_picker(ui, tab, palette)
                                {
                                    commands.push(Command::Sidebar(SidebarCmd::PresetIcon(icon)));
                                }
                                let mut name = tab.title.clone();
                                let classification_width = if new_preset {
                                    crate::ui::constants::PRESET_CLASSIFICATION_WIDTH
                                        + crate::ui::constants::BUTTON_GROUP_GAP
                                } else {
                                    0.0
                                };
                                let name_width =
                                    (ui.available_width() - classification_width).max(80.0);
                                if input_field(
                                    ui,
                                    &mut name,
                                    &ui_text("Preset name"),
                                    name_width,
                                    false,
                                    80,
                                    palette,
                                )
                                .changed()
                                {
                                    commands.push(Command::Sidebar(SidebarCmd::PresetName(name)));
                                }
                                if new_preset
                                    && let Some(default) = preset_classification(
                                        ui,
                                        palette,
                                        preset.is_default,
                                        true,
                                        Some(crate::ui::constants::PRESET_CLASSIFICATION_WIDTH),
                                    )
                                {
                                    commands
                                        .push(Command::Sidebar(SidebarCmd::PresetDefault(default)));
                                }
                            });
                            ui.add_space(SPACE_8);
                            render_sidebar_customize(
                                ui,
                                ws,
                                &preset.layout,
                                palette,
                                commands,
                                ui.available_width(),
                            );
                        });
                        let saved = ws
                            .settings
                            .sidebar_presets
                            .iter()
                            .find(|saved| saved.id == preset.id);
                        if owner && preset.is_dirty(saved) {
                            ui.add_space(SPACE_8);
                            crate::ui::widgets::button_group_row(ui, |ui| {
                                let save = ui
                                    .add_enabled_ui(!tab.title.trim().is_empty(), |ui| {
                                        action_button(
                                            ui,
                                            &ui_text("Save changes"),
                                            ButtonStyle::Primary,
                                            None,
                                            palette,
                                        )
                                    })
                                    .inner;
                                if save.clicked() {
                                    commands.push(Command::Sidebar(SidebarCmd::SavePreset));
                                }
                                if action_button(
                                    ui,
                                    &ui_text("Cancel"),
                                    ButtonStyle::Small,
                                    None,
                                    palette,
                                )
                                .clicked()
                                {
                                    commands.push(Command::Sidebar(SidebarCmd::DiscardPreset));
                                }
                            });
                        }
                    });
                });
        });
    });
    ui.add_space(SPACE_24);
}

fn preset_classification(
    ui: &mut egui::Ui,
    palette: &Palette,
    is_default: bool,
    editable: bool,
    width: Option<f32>,
) -> Option<bool> {
    use crate::i18n::ui_text;
    use crate::ui::widgets::select_option_with_detail;
    use crate::ui::widgets::select_popup;
    let mut selected = None;
    select_popup(
        ui,
        &ui_text(if is_default { "Default" } else { "Optional" }),
        width,
        palette,
        |ui| {
            for (default, label, detail) in [
                (true, "Default", "New members start with this preset"),
                (false, "Optional", "Members can choose to add this preset"),
            ] {
                let title = ui_text(label);
                let description = ui_text(detail);
                ui.add_enabled_ui(editable || is_default == default, |ui| {
                    if select_option_with_detail(
                        ui,
                        &title,
                        Some(&description),
                        is_default == default,
                        palette,
                    ) && is_default != default
                    {
                        selected = Some(default);
                    }
                });
            }
        },
    );
    selected
}
