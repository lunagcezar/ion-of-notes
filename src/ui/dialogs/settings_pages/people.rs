//! Workspace roster and groups.

use crate::collab::Role;
use crate::model::{Workspace, WorkspaceGroup};
use crate::ui::commands::Command;
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::view::SharingView;

pub(in crate::ui::dialogs) fn render_people_settings(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    sharing: &SharingView,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    let id = ui.scope_id().with("people_tab");
    let mut tab = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| "members".to_owned());
    if !rows.iter().any(|row| row.id == tab)
        && let Some(row) = rows.first()
    {
        tab = row.id.to_string();
    }
    ui.horizontal_wrapped(|ui| {
        for row in rows {
            if crate::ui::widgets::tab_button(ui, row.title, tab == row.id, None, palette).clicked()
            {
                tab = row.id.to_owned();
            }
        }
    });
    ui.ctx().data_mut(|data| data.insert_temp(id, tab.clone()));
    ui.separator();
    if tab == "groups" {
        groups(ui, ws, sharing, palette);
        return;
    }
    let directory_id = id.with(("directory", &ws.settings.id));
    let mut directory = ws.settings.people_directory
        && ui
            .ctx()
            .data(|data| data.get_temp::<bool>(directory_id).unwrap_or_default());
    ui.horizontal_wrapped(|ui| {
        if ws.settings.people_directory {
            ui.toggle_value(&mut directory, "Directory");
        }
        if ui.button("Invite people…").clicked() {
            commands.push(Command::OpenShare);
        }
        let search_id = id.with("filter");
        let mut search = ui
            .ctx()
            .data(|data| data.get_temp::<String>(search_id))
            .unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut search).hint_text("Filter by name or email"));
        ui.ctx()
            .data_mut(|data| data.insert_temp(search_id, search));
    });
    ui.ctx()
        .data_mut(|data| data.insert_temp(directory_id, directory));
    let search = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id.with("filter")))
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let mut count = 0;
    for member in sharing.members.iter().filter(|member| {
        (member.role == Role::Guest) == (tab == "guests")
            && (member.name.to_lowercase().contains(&search)
                || member.email.to_lowercase().contains(&search))
    }) {
        count += 1;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let name = ui.strong(&member.name);
                if ws.settings.hover_cards {
                    name.on_hover_ui(|ui| {
                        ui.strong(&member.name);
                        ui.label(&member.email);
                        ui.colored_label(palette.muted, member.role.label());
                    });
                }
                ui.colored_label(palette.muted, &member.email);
                if directory && ws.settings.recent_activity {
                    let mut pages: Vec<_> = ws
                        .pages
                        .iter()
                        .filter(|page| {
                            !page.trashed
                                && !page.archived
                                && (page.created_by == member.id || page.created_by == member.name)
                        })
                        .collect();
                    pages.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                    for page in pages.into_iter().take(3) {
                        if ui.small_button(&page.title).clicked() {
                            commands.push(Command::SelectPage(page.id.clone()));
                        }
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(member.role.label());
            });
        });
        ui.separator();
    }
    if count == 0 {
        ui.colored_label(palette.muted, "No matching people.");
    }
}

fn groups(ui: &mut egui::Ui, ws: &mut Workspace, sharing: &SharingView, palette: &Palette) {
    let id = ui.scope_id().with(("group_name", &ws.settings.id));
    let mut name = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text("Group name")
                .char_limit(65),
        );
        let value = name.trim();
        let available = !value.is_empty()
            && !ws
                .settings
                .groups
                .iter()
                .any(|group| group.name.eq_ignore_ascii_case(value));
        if ui
            .add_enabled(available, egui::Button::new("Create group"))
            .clicked()
        {
            ws.settings.groups.push(WorkspaceGroup {
                id: uuid::Uuid::new_v4().to_string(),
                name: value.to_owned(),
                members: vec![],
            });
            name.clear();
        }
    });
    ui.ctx().data_mut(|data| data.insert_temp(id, name));
    let mut remove = None;
    for group in &mut ws.settings.groups {
        egui::CollapsingHeader::new(&group.name)
            .id_salt(&group.id)
            .show(ui, |ui| {
                for person in sharing.members.iter() {
                    let mut included = group.members.contains(&person.id);
                    if ui.checkbox(&mut included, &person.name).changed() {
                        if included {
                            group.members.push(person.id.clone());
                        } else {
                            group.members.retain(|member| member != &person.id);
                        }
                    }
                }
                if ui.small_button("Remove group").clicked() {
                    remove = Some(group.id.clone());
                }
            });
    }
    if let Some(id) = remove {
        ws.settings.groups.retain(|group| group.id != id);
    }
    if ws.settings.groups.is_empty() {
        ui.colored_label(palette.muted, "No groups yet.");
    }
}
