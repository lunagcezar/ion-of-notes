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
                            text.trim() == ws.name.trim(),
                            egui::Button::new(
                                egui::RichText::new("Delete workspace").color(palette.danger),
                            ),
                        )
                        .clicked()
                    {
                        commands.push(Command::DeleteWorkspace(
                            ws.settings.id.clone(),
                            text.trim().to_string(),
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
    use crate::ui::constants::{
        SETTINGS_SIDEBAR_PREVIEW_GAP, SETTINGS_SIDEBAR_PREVIEW_WIDTH, SPACE_8, SPACE_12, SPACE_16,
        SPACE_24,
    };
    use crate::ui::widgets::{ButtonStyle, action_button};
    use egui_material_icons::icons::ICON_ADD;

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
    ui.add_space(SPACE_16);
    ui.scope(|ui| {
        let spacing_x = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = SETTINGS_SIDEBAR_PREVIEW_GAP;
        ui.horizontal_top(|ui| {
            let total = ui.available_width();
            let catalog_width =
                (total - SETTINGS_SIDEBAR_PREVIEW_WIDTH - SETTINGS_SIDEBAR_PREVIEW_GAP).max(220.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = spacing_x;
                ui.set_width(catalog_width);
                ui.spacing_mut().item_spacing.y = SPACE_12;
                render_preset_catalog(ui, ws, draft, owner, palette, commands);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = spacing_x;
                ui.set_width(SETTINGS_SIDEBAR_PREVIEW_WIDTH);
                render_preset_preview(ui, ws, draft, owner, palette, commands);
            });
        });
    });
    ui.add_space(SPACE_24);
}

fn render_preset_catalog(
    ui: &mut egui::Ui,
    ws: &Workspace,
    draft: Option<&crate::model::SidebarPreset>,
    owner: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::ui_text;
    use crate::ui::constants::{PRESET_CLASSIFICATION_WIDTH, SPACE_8};
    use crate::ui::render::sidebar_tab_icon;
    use crate::ui::widgets::{ButtonStyle, action_button, menu_popup, select_option};
    use egui_material_icons::icons::{ICON_HOME, ICON_MORE_HORIZ};

    for is_default in [true, false] {
        ui.weak(ui_text(if is_default {
            "Default tabs"
        } else {
            "Optional tabs"
        }));
        if is_default {
            ui.push_id("home_preset_row", |ui| {
                let selected = draft.is_none();
                let clicked = preset_row_button(
                    ui,
                    &ui_text("Home"),
                    ICON_HOME,
                    selected,
                    PRESET_CLASSIFICATION_WIDTH,
                    palette,
                    |ui| {
                        let _ = preset_classification(
                            ui,
                            palette,
                            true,
                            false,
                            Some(PRESET_CLASSIFICATION_WIDTH),
                        );
                    },
                );
                if clicked {
                    commands.push(Command::Sidebar(SidebarCmd::DiscardPreset));
                }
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
            ui.push_id(&preset.id, |ui| {
                let selected = draft.is_some_and(|current| current.id == preset.id);
                let controls_width =
                    PRESET_CLASSIFICATION_WIDTH + if owner { SPACE_8 + 30.0 } else { 0.0 };
                let mut delete = false;
                let mut default = None;
                let clicked = preset_row_button(
                    ui,
                    &tab.title,
                    sidebar_tab_icon(tab),
                    selected,
                    controls_width,
                    palette,
                    |ui| {
                        if owner {
                            let more = action_button(
                                ui,
                                "",
                                ButtonStyle::Small,
                                Some(ICON_MORE_HORIZ),
                                palette,
                            )
                            .on_hover_text(ui_text("More"));
                            let delete_label = ui_text("Delete preset");
                            menu_popup(&more, palette).show(|ui| {
                                ui.set_width(crate::ui::widgets::menu_text_width(
                                    ui,
                                    &[&delete_label],
                                    palette,
                                ));
                                if select_option(ui, &delete_label, false, palette) {
                                    delete = true;
                                }
                            });
                        }
                        default = preset_classification(
                            ui,
                            palette,
                            is_default,
                            owner,
                            Some(PRESET_CLASSIFICATION_WIDTH),
                        );
                    },
                );
                if delete {
                    commands.push(Command::Sidebar(SidebarCmd::DeletePreset(
                        preset.id.clone(),
                    )));
                }
                if let Some(default) = default {
                    commands.push(Command::Sidebar(SidebarCmd::PublishedPresetDefault(
                        preset.id.clone(),
                        default,
                    )));
                }
                if clicked {
                    commands.push(Command::Sidebar(SidebarCmd::EditPreset(Some(
                        preset.id.clone(),
                    ))));
                }
            });
        }
        ui.add_space(crate::ui::constants::SPACE_12);
    }
}

fn render_preset_preview(
    ui: &mut egui::Ui,
    ws: &Workspace,
    draft: Option<&crate::model::SidebarPreset>,
    owner: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::ui_text;
    use crate::model::SidebarTab;
    use crate::ui::constants::{SPACE_4, SPACE_8, SPACE_12};
    use crate::ui::render::render_sidebar_customize;
    use crate::ui::widgets::{ButtonStyle, action_button, button_group_row};

    egui::Frame::new()
        .fill(palette.sidebar)
        .corner_radius(8.0)
        .inner_margin(SPACE_12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(preset) = draft.filter(|preset| preset.tab().is_some()) {
                let Some(tab) = preset.tab() else {
                    return;
                };
                let new_preset = !ws
                    .settings
                    .sidebar_presets
                    .iter()
                    .any(|saved| saved.id == preset.id);
                ui.push_id(("sidebar_preset_editor", &preset.id), |ui| {
                    preset_preview_header(
                        ui,
                        tab,
                        &tab.title,
                        true,
                        new_preset.then_some(preset.is_default),
                        owner,
                        palette,
                        commands,
                    );
                    ui.add_space(SPACE_8);
                    ui.add_enabled_ui(owner, |ui| {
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
                        button_group_row(ui, |ui| {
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
                return;
            }
            let mut layout = crate::model::SidebarLayout::default();
            layout.initialize_shortcuts();
            let home_tab = SidebarTab {
                id: "workspace".to_owned(),
                title: "Home".to_owned(),
                icon: None,
                preset_id: None,
            };
            ui.push_id("sidebar_home_preview", |ui| {
                preset_preview_header(
                    ui,
                    &home_tab,
                    &ui_text("Home"),
                    false,
                    None,
                    owner,
                    palette,
                    commands,
                );
                ui.add_space(SPACE_4);
                ui.weak(ui_text("Built-in · Default"));
                ui.add_space(SPACE_8);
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
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn preset_preview_header(
    ui: &mut egui::Ui,
    tab: &crate::model::SidebarTab,
    title: &str,
    editing: bool,
    new_preset: Option<bool>,
    owner: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::{t, ui_text};
    use crate::ui::constants::{BUTTON_GROUP_GAP, PRESET_CLASSIFICATION_WIDTH};
    use crate::ui::render::{sidebar_icon_picker, sidebar_tab_icon};
    use crate::ui::widgets::{ButtonStyle, action_button, button_group_row, input_field};
    use egui_material_icons::icons::ICON_CONTENT_COPY;

    button_group_row(ui, |ui| {
        if editing && owner {
            if let Some(icon) = sidebar_icon_picker(ui, tab, palette) {
                commands.push(Command::Sidebar(SidebarCmd::PresetIcon(icon)));
            }
        } else {
            let _ = ui.add_enabled_ui(false, |ui| {
                action_button(
                    ui,
                    "",
                    ButtonStyle::Small,
                    Some(sidebar_tab_icon(tab)),
                    palette,
                )
            });
        }
        let classification_width = if new_preset.is_some() {
            PRESET_CLASSIFICATION_WIDTH
        } else {
            0.0
        };
        let copy_width = 30.0;
        let mut reserve = BUTTON_GROUP_GAP + copy_width;
        if classification_width > 0.0 {
            reserve += BUTTON_GROUP_GAP + classification_width;
        }
        let name_width = (ui.available_width() - reserve).max(80.0);
        let mut name = title.to_owned();
        let title_response = ui
            .add_enabled_ui(editing && owner, |ui| {
                input_field(
                    ui,
                    &mut name,
                    &ui_text("Preset name"),
                    name_width,
                    false,
                    80,
                    palette,
                )
            })
            .inner;
        if editing && owner && title_response.changed() {
            commands.push(Command::Sidebar(SidebarCmd::PresetName(name)));
        }
        if editing
            && let Some(is_default) = new_preset
            && let Some(default) = preset_classification(
                ui,
                palette,
                is_default,
                owner,
                Some(PRESET_CLASSIFICATION_WIDTH),
            )
        {
            commands.push(Command::Sidebar(SidebarCmd::PresetDefault(default)));
        }
        let copy = ui
            .add_enabled_ui(owner, |ui| {
                action_button(ui, "", ButtonStyle::Small, Some(ICON_CONTENT_COPY), palette)
            })
            .inner
            .on_hover_text(t("duplicate"));
        if copy.clicked() {
            commands.push(Command::Sidebar(SidebarCmd::DuplicatePreset));
        }
    });
}

fn preset_row_button(
    ui: &mut egui::Ui,
    title: &str,
    icon: egui_material_icons::MaterialIcon,
    selected: bool,
    controls_width: f32,
    palette: &Palette,
    controls: impl FnOnce(&mut egui::Ui),
) -> bool {
    use crate::ui::constants::{
        FONT_ROW, ICON_SIZE, ROW_ICON_INSET, ROW_LABEL_INSET, ROW_RADIUS,
        SIDEBAR_PRESET_ROW_HEIGHT, SPACE_8,
    };

    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, SIDEBAR_PRESET_ROW_HEIGHT),
        egui::Sense::click(),
    );
    let fill = if selected {
        palette.selected
    } else if response.hovered() {
        palette.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(ROW_RADIUS), fill);
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.left() + ROW_ICON_INSET + ICON_SIZE / 2.0,
            rect.center().y,
        ),
        egui::Vec2::splat(ICON_SIZE),
    );
    draw_material_icon(
        ui.painter(),
        icon_rect,
        icon,
        if selected {
            palette.text
        } else {
            palette.muted
        },
    );
    let reserved = controls_width + 2.0 * SPACE_8;
    let label_width = (rect.width() - ROW_LABEL_INSET - reserved).max(1.0);
    let galley = egui::WidgetText::from(
        egui::RichText::new(title)
            .font(crate::ui::palette::strong_font(FONT_ROW))
            .color(palette.text),
    )
    .into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        label_width,
        egui::FontSelection::Default,
    );
    ui.painter().galley(
        egui::pos2(
            rect.left() + ROW_LABEL_INSET,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        palette.text,
    );
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title));
    let controls_rect = egui::Rect::from_min_max(
        egui::pos2(
            (rect.right() - SPACE_8 - controls_width).max(rect.left() + ROW_LABEL_INSET),
            rect.top(),
        ),
        egui::pos2(rect.right() - SPACE_8, rect.bottom()),
    );
    let mut controls_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("preset_row_controls")
            .max_rect(controls_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    controls_ui.set_clip_rect(controls_ui.clip_rect().intersect(rect));
    controls_ui.spacing_mut().item_spacing.x = SPACE_8;
    controls(&mut controls_ui);
    let pointer_in_controls = ui
        .ctx()
        .pointer_interact_pos()
        .is_some_and(|pos| controls_rect.contains(pos));
    response.clicked() && !pointer_in_controls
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

/// Render the Workspace → Encryption settings page.
pub(in crate::ui::dialogs) fn render_e2ee_settings(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    let mut section = "";
    for row in rows {
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        match row.id {
            "e2ee_status" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    if view.e2ee.mode == crate::model::WorkspaceContentMode::E2ee
                        && !view.e2ee.pending_setup
                    {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text("End-to-end encrypted"))
                                .size(crate::ui::constants::FONT_CAPTION)
                                .color(palette.accent),
                        );
                    } else if ws.pages.is_empty()
                        && ws.comments.is_empty()
                        && ws.file_uploads.is_empty()
                        && ws.databases.is_empty()
                        && ws.assets.is_empty()
                    {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("Enable E2EE"),
                            crate::ui::widgets::ButtonStyle::Small,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::EnableE2eeWorkspace);
                        }
                    } else if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Create encrypted workspace"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::OpenE2eeWorkspaceCreate);
                    }
                });
            }
            "e2ee_lock" => {
                let encrypted =
                    ws.settings.content_mode == crate::model::WorkspaceContentMode::E2ee;
                if !encrypted {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text("Conventional workspace"))
                                .size(crate::ui::constants::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    });
                    continue;
                }
                if view.e2ee.unlocked {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("Lock workspace"),
                            crate::ui::widgets::ButtonStyle::Small,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::LockE2ee);
                        }
                    });
                } else if view.e2ee.device_trusted && !view.e2ee.recovery_unlock {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("Unlock on this device"),
                            crate::ui::widgets::ButtonStyle::Primary,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::UnlockE2eeWithDevice);
                        }
                    });
                    ui.label(
                        egui::RichText::new(crate::i18n::ui_text(
                            "Unlock this workspace on your trusted device. Your recovery key is only needed on a new or revoked device.",
                        ))
                        .size(crate::ui::constants::FONT_CAPTION)
                        .color(palette.muted),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(crate::i18n::ui_text(
                                    "Use recovery key instead",
                                ))
                                .size(crate::ui::constants::FONT_CAPTION)
                                .color(palette.accent),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::UseE2eeRecoveryKey);
                    }
                    ui.add_space(crate::ui::constants::SPACE_10);
                } else {
                    ui.label(
                        egui::RichText::new(crate::i18n::ui_text(row.title))
                            .font(crate::ui::palette::strong_font(
                                crate::ui::constants::FONT_CAPTION,
                            ))
                            .color(palette.text),
                    );
                    ui.label(
                        egui::RichText::new(crate::i18n::ui_text(
                            "Workspace locked. Enter the recovery key to unlock on this device.",
                        ))
                        .size(crate::ui::constants::FONT_CAPTION)
                        .color(palette.muted),
                    );
                    let mut key = view.e2ee.unlock_input.clone();
                    let edit = ui.add(
                        crate::ui::widgets::text_field(&mut key)
                            .hint_text(crate::i18n::ui_text("Recovery key"))
                            .desired_width(f32::INFINITY),
                    );
                    if edit.changed() {
                        commands.push(Command::SetE2eeUnlockInput(key));
                    }
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Unlock workspace"),
                        crate::ui::widgets::ButtonStyle::Primary,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::UnlockE2ee);
                    }
                    ui.add_space(crate::ui::constants::SPACE_10);
                }
            }
            "e2ee_recovery" => {
                if ws.settings.content_mode != crate::model::WorkspaceContentMode::E2ee {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text(
                                "Recovery keys are available for encrypted workspaces.",
                            ))
                            .size(crate::ui::constants::FONT_CAPTION)
                            .color(palette.muted),
                        );
                    });
                    continue;
                }
                if let Some(key) = &view.e2ee.recovery_key {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        ui.horizontal(|ui| {
                            if crate::ui::widgets::action_button(
                                ui,
                                &crate::i18n::ui_text("Copy recovery key"),
                                crate::ui::widgets::ButtonStyle::Small,
                                None,
                                palette,
                            )
                            .clicked()
                            {
                                commands.push(Command::CopyE2eeRecoveryKey);
                            }
                            if crate::ui::widgets::action_button(
                                ui,
                                &crate::i18n::ui_text("I saved it"),
                                crate::ui::widgets::ButtonStyle::Small,
                                None,
                                palette,
                            )
                            .clicked()
                            {
                                commands.push(Command::DismissE2eeRecoveryKey);
                            }
                        });
                    });
                    ui.label(
                        egui::RichText::new(crate::i18n::ui_text(
                            "Store this recovery key offline. It is shown only after setup and is required to unlock on a new device.",
                        ))
                        .size(crate::ui::constants::FONT_MICRO)
                        .color(palette.danger),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(key)
                                .monospace()
                                .size(crate::ui::constants::FONT_CAPTION)
                                .color(palette.text),
                        )
                        .wrap(),
                    );
                } else {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text(
                                "Use your saved recovery key only when no trusted device is available.",
                            ))
                            .size(crate::ui::constants::FONT_CAPTION)
                            .color(palette.muted),
                        );
                    });
                }
            }
            "e2ee_devices" => {
                if ws.settings.content_mode != crate::model::WorkspaceContentMode::E2ee {
                    continue;
                }
                setting_row(ui, row.title, row.description, palette, |ui| {
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Refresh devices"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::RefreshE2eeDevices);
                    }
                });
                if let Some(target) = view.e2ee.revoke_target.as_deref()
                    && view.e2ee.devices.iter().any(|device| {
                        device.device_id == target
                            && device.member_id == view.e2ee.member_id
                            && device.revoked_at.is_none()
                    })
                {
                    render_device_revocation_details(ui, &view.e2ee, target, palette, commands);
                }
                if view.e2ee.device_trusted {
                    let mut input = view.e2ee.pairing_request.clone();
                    if ui
                        .add(
                            crate::ui::widgets::text_field(&mut input)
                                .hint_text(crate::i18n::ui_text("Paste pairing request")),
                        )
                        .changed()
                    {
                        commands.push(Command::SetPairingRequest(input));
                    }
                    if !view.e2ee.pairing_request.is_empty()
                        && crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("Approve pairing"),
                            crate::ui::widgets::ButtonStyle::Small,
                            None,
                            palette,
                        )
                        .clicked()
                    {
                        commands.push(Command::ApprovePairing);
                    }
                } else if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Copy pairing request"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::CopyPairingRequest);
                }
                if let Some(device_id) = &view.e2ee.device_id {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {device_id}",
                            crate::i18n::ui_text("This device")
                        ))
                        .size(crate::ui::constants::FONT_CAPTION)
                        .color(palette.muted),
                    );
                    if !view.e2ee.device_trusted {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text("Needs verification"))
                                .size(crate::ui::constants::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    }
                }
                if let Some(public_key) = &view.e2ee.device_public_key {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {}…",
                            crate::i18n::ui_text("Device key"),
                            public_key.chars().take(16).collect::<String>()
                        ))
                        .size(crate::ui::constants::FONT_MICRO)
                        .color(palette.muted),
                    );
                }
                for device in view.e2ee.devices.iter() {
                    let revoked = device.revoked_at.is_some();
                    let is_this = view.e2ee.device_id.as_deref() == Some(device.device_id.as_str());
                    let status = if revoked {
                        crate::i18n::ui_text("Revoked")
                    } else if device.is_trusted() {
                        crate::i18n::ui_text("Trusted")
                    } else {
                        crate::i18n::ui_text("Needs verification")
                    };
                    let this_suffix = if is_this {
                        format!(" · {}", crate::i18n::ui_text("This device"))
                    } else {
                        String::new()
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}{} · {status}",
                                device.label, device.device_id, this_suffix
                            ))
                            .size(crate::ui::constants::FONT_CAPTION)
                            .color(if revoked {
                                palette.muted
                            } else {
                                palette.text
                            }),
                        );
                        if !revoked
                            && !device.is_trusted()
                            && !is_this
                            && view.e2ee.device_trusted
                            && crate::ui::widgets::action_button(
                                ui,
                                &crate::i18n::ui_text("Verify device"),
                                crate::ui::widgets::ButtonStyle::Small,
                                None,
                                palette,
                            )
                            .clicked()
                        {
                            commands.push(Command::StartE2eeVerification(device.device_id.clone()));
                        }
                        if !revoked
                            && !is_this
                            && view.e2ee.device_trusted
                            && device.member_id == view.e2ee.member_id
                        {
                            let confirming = view.e2ee.revoke_target.as_deref()
                                == Some(device.device_id.as_str());
                            render_device_revocation_button(
                                ui,
                                &device.device_id,
                                confirming,
                                palette,
                                commands,
                            );
                        }
                    });
                }
                for verification in view.e2ee.verifications.iter() {
                    ui.add_space(crate::ui::constants::SPACE_12);
                    ui.label(
                        egui::RichText::new(crate::i18n::ui_text(
                            "Compare this code with the other device:",
                        ))
                        .size(crate::ui::constants::FONT_CAPTION)
                        .color(palette.text),
                    );
                    if let Some(code) = &verification.code {
                        let display = if code.len() == 6 {
                            format!("{} {}", &code[..3], &code[3..])
                        } else {
                            code.clone()
                        };
                        ui.label(
                            egui::RichText::new(display)
                                .monospace()
                                .strong()
                                .size(crate::ui::constants::FONT_TITLE)
                                .color(palette.text),
                        );
                    }
                    if verification.current_is_target
                        && verification.code.is_some()
                        && !verification.target_confirmed
                    {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("They match"),
                            crate::ui::widgets::ButtonStyle::Primary,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::AckE2eeVerification(
                                verification.challenge_id.clone(),
                            ));
                        }
                    } else if verification.current_is_initiator
                        && verification.target_confirmed
                        && verification.code.is_some()
                    {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("They match"),
                            crate::ui::widgets::ButtonStyle::Primary,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::ConfirmE2eeVerification(
                                verification.challenge_id.clone(),
                            ));
                        }
                    } else {
                        ui.label(
                            egui::RichText::new(crate::i18n::ui_text(
                                "Waiting for the other device to confirm.",
                            ))
                            .size(crate::ui::constants::FONT_MICRO)
                            .color(palette.muted),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(error) = &view.e2ee.error {
        ui.colored_label(palette.danger, error);
    } else if let Some(status) = &view.e2ee.status {
        ui.colored_label(palette.accent, status);
    }
}

fn render_device_revocation_button(
    ui: &mut egui::Ui,
    device: &str,
    _confirming: bool,
    palette: &crate::ui::palette::Palette,
    commands: &mut Vec<crate::ui::commands::Command>,
) {
    if crate::ui::widgets::action_button(
        ui,
        &crate::i18n::ui_text("Revoke device"),
        crate::ui::widgets::ButtonStyle::Small,
        None,
        palette,
    )
    .clicked()
    {
        commands.push(crate::ui::commands::Command::SelectE2eeRevocation(Some(
            device.to_owned(),
        )));
    }
}

fn render_device_revocation_details(
    ui: &mut egui::Ui,
    state: &crate::ui::view::E2eeView,
    device: &str,
    palette: &crate::ui::palette::Palette,
    commands: &mut Vec<crate::ui::commands::Command>,
) {
    if let Some(impact) = state
        .revocation_impact
        .as_ref()
        .filter(|impact| impact.device_id == device)
    {
        ui.label(crate::i18n::ui_text(&format!(
            "Revoking this device affects {} shared encrypted pages; {} can update automatically.",
            impact.affected_pages, impact.auto_updatable_pages
        )));
        let losing = impact.pages_losing_last_administrator.len();
        if losing > 0 {
            ui.label(crate::i18n::ui_text(&format!(
                "{losing} will lose the only administering device; admit another full-access device first, or continue emergency revocation."
            )));
        }
    } else {
        ui.label(crate::i18n::ui_text("Checking affected encrypted pages…"));
    }
    ui.horizontal_wrapped(|ui| {
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::ui_text("Confirm device revocation"),
            crate::ui::widgets::ButtonStyle::Small,
            None,
            palette,
        )
        .clicked()
        {
            commands.push(crate::ui::commands::Command::ConfirmE2eeRevocation(
                device.to_owned(),
            ));
        }
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::t("cancel"),
            crate::ui::widgets::ButtonStyle::Small,
            None,
            palette,
        )
        .clicked()
        {
            commands.push(crate::ui::commands::Command::SelectE2eeRevocation(None));
        }
    });
}
