//! Workspace roster and groups.

use crate::collab::{Member, Role};
use crate::model::{Workspace, WorkspaceGroup};
use crate::ui::commands::Command;
use crate::ui::constants::{
    PEOPLE_ACTION_WIDTH, PEOPLE_DIALOG_WIDTH, PEOPLE_SEARCH_WIDTH, SPACE_6, SPACE_8, SPACE_12,
    SPACE_16, SPACE_24, SPACE_28, TAB_BUTTON_HEIGHT,
};
use crate::ui::invite::parse_invite_emails;
use crate::ui::palette::Palette;
use crate::ui::people::{InviteDraft, PeopleAction, PeopleDialog, PeopleOperation, PeopleState};
use crate::ui::settings_search::SettingsRow;
use crate::ui::view::{SharingView, ViewState};
use crate::ui::widgets::{
    ButtonStyle, action_button, avatar, popover_frame, primary_button, tab_button,
    tab_button_with_detail, tab_strip,
};
use egui_material_icons::icons::{ICON_GROUP, ICON_MORE_HORIZ, ICON_PERSON_ADD};

pub(in crate::ui::dialogs) fn render_people_settings(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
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
    let sharing = &view.sharing;
    let people = &view.settings.people;
    let actor = view.settings.roster_role;
    let guests = sharing
        .members
        .iter()
        .filter(|member| member.role == Role::Guest)
        .count();
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), TAB_BUTTON_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if tab != "groups" && actor.is_some_and(|role| role.can_manage(Role::Guest)) {
                let invite = ui.add_enabled_ui(!people.busy, |ui| {
                    action_button(
                        ui,
                        "Add members",
                        ButtonStyle::Primary,
                        Some(ICON_PERSON_ADD),
                        palette,
                    )
                });
                if invite.inner.clicked() {
                    commands.push(Command::People(PeopleAction::Open(PeopleDialog::Invite(
                        InviteDraft {
                            addresses: String::new(),
                            role: Role::Member,
                            message: String::new(),
                        },
                    ))));
                }
                ui.add_space(SPACE_12);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                tab_strip(ui, |ui| {
                    for row in rows {
                        let detail = match row.id {
                            "guests" => guests,
                            "members" => sharing.members.len() - guests,
                            "groups" => ws.settings.groups.len(),
                            _ => 0,
                        }
                        .to_string();
                        if tab_button_with_detail(
                            ui,
                            row.title,
                            tab == row.id,
                            None,
                            Some(&detail),
                            palette,
                        )
                        .clicked()
                        {
                            tab = row.id.to_owned();
                        }
                    }
                });
            });
        },
    );
    ui.ctx().data_mut(|data| data.insert_temp(id, tab.clone()));
    ui.separator();
    let directory_id = id.with(("directory", &ws.settings.id));
    let mut directory = ws.settings.people_directory
        && ui
            .ctx()
            .data(|data| data.get_temp::<bool>(directory_id).unwrap_or_default());
    let search_id = id.with(("filter", &ws.settings.id, &tab));
    let mut query = ui
        .ctx()
        .data(|data| data.get_temp::<String>(search_id))
        .unwrap_or_default();
    ui.add_space(SPACE_8);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let width = PEOPLE_SEARCH_WIDTH.min(ui.available_width());
            let hint = if tab == "groups" {
                "Search groups"
            } else {
                "Search by name or email"
            };
            ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text(hint)
                    .desired_width(width)
                    .margin(egui::Margin::symmetric(SPACE_12 as i8, SPACE_6 as i8))
                    .min_size(egui::vec2(width, TAB_BUTTON_HEIGHT)),
            );
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if tab != "groups"
                    && ws.settings.people_directory
                    && tab_button(ui, "Directory", directory, Some(ICON_GROUP), palette).clicked()
                {
                    directory = !directory;
                }
            });
        });
    });
    ui.ctx().data_mut(|data| {
        data.insert_temp(directory_id, directory);
        data.insert_temp(search_id, query.clone());
    });
    ui.add_space(SPACE_8);
    let search = query.trim().to_lowercase();
    if tab == "groups" {
        groups(ui, ws, sharing, palette, &search);
        return;
    }
    if people.dialog.is_none() {
        render_status(ui, people, palette);
    }
    ui.horizontal(|ui| {
        ui.colored_label(palette.muted, "Person");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(if tab == "guests" { "Actions" } else { "Role" })
                        .color(palette.muted),
                )
                .halign(egui::Align::RIGHT),
            );
        });
    });
    ui.separator();
    let mut count = 0;
    for member in sharing.members.iter().filter(|member| {
        (member.role == Role::Guest) == (tab == "guests")
            && (member.name.to_lowercase().contains(&search)
                || member.email.to_lowercase().contains(&search))
    }) {
        count += 1;
        ui.push_id(&member.id, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_8;
                avatar(ui, &member.name, "?", SPACE_28, palette);
                let width = (ui.available_width() - PEOPLE_ACTION_WIDTH).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(width);
                        let name = ui.add(
                            egui::Label::new(egui::RichText::new(&member.name).strong()).truncate(),
                        );
                        if ws.settings.hover_cards {
                            name.on_hover_ui(|ui| {
                                ui.strong(&member.name);
                                ui.label(&member.email);
                                ui.colored_label(palette.muted, member.role.label());
                            });
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&member.email).color(palette.muted),
                            )
                            .truncate(),
                        );
                        if directory && ws.settings.recent_activity {
                            let mut pages: Vec<_> = ws
                                .pages
                                .iter()
                                .filter(|page| {
                                    !page.trashed
                                        && !page.archived
                                        && (page.created_by == member.id
                                            || page.created_by == member.name)
                                })
                                .collect();
                            pages.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                            for page in pages.into_iter().take(3) {
                                if action_button(ui, &page.title, ButtonStyle::Small, None, palette)
                                    .clicked()
                                {
                                    commands.push(Command::SelectPage(page.id.clone()));
                                }
                            }
                        }
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(actor) = actor.filter(|role| role.can_manage(member.role)) {
                        member_menu(ui, member, actor, people.busy, palette, commands);
                    } else if member.role != Role::Guest {
                        ui.add(egui::Label::new(member.role.label()).halign(egui::Align::RIGHT));
                    }
                });
            })
        });
        ui.separator();
    }
    if count == 0 {
        ui.colored_label(palette.muted, "No matching people.");
    }
}

fn groups(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    sharing: &SharingView,
    palette: &Palette,
    search: &str,
) {
    let id = ui.scope_id().with(("group_name", &ws.settings.id));
    let mut name = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text("Group name")
                .margin(egui::Margin::symmetric(SPACE_12 as i8, SPACE_6 as i8))
                .min_size(egui::vec2(0.0, TAB_BUTTON_HEIGHT))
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
            .add_enabled_ui(available, |ui| {
                action_button(ui, "Create group", ButtonStyle::Primary, None, palette)
            })
            .inner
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
    let mut found = false;
    for group in ws
        .settings
        .groups
        .iter_mut()
        .filter(|group| group.name.to_lowercase().contains(search))
    {
        found = true;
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
                if action_button(ui, "Remove group", ButtonStyle::Small, None, palette).clicked() {
                    remove = Some(group.id.clone());
                }
            });
    }
    if let Some(id) = remove {
        ws.settings.groups.retain(|group| group.id != id);
    }
    if !found {
        ui.colored_label(
            palette.muted,
            if search.is_empty() {
                "No groups yet."
            } else {
                "No matching groups."
            },
        );
    }
}

fn member_menu(
    ui: &mut egui::Ui,
    member: &Member,
    actor: Role,
    busy: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let guest = member.role == Role::Guest;
    let trigger = ui
        .add_enabled_ui(!busy, |ui| {
            action_button(
                ui,
                if guest { "" } else { member.role.label() },
                ButtonStyle::Small,
                Some(if guest {
                    ICON_MORE_HORIZ
                } else {
                    egui_material_icons::icons::ICON_EXPAND_MORE
                }),
                palette,
            )
        })
        .inner
        .on_hover_text(if guest {
            "Guest actions"
        } else {
            "Change role"
        });
    egui::Popup::menu(&trigger)
        .frame(popover_frame(palette))
        .show(|ui| {
            if guest {
                if actor.can_manage(Role::Admin)
                    && action_button(ui, "Promote to admin", ButtonStyle::Small, None, palette)
                        .clicked()
                {
                    commands.push(Command::People(PeopleAction::Run(
                        PeopleOperation::SetRole(member.id.clone(), Role::Admin),
                    )));
                    ui.close();
                }
                if ui
                    .button(egui::RichText::new("Remove guest").color(palette.danger))
                    .clicked()
                {
                    commands.push(Command::People(PeopleAction::Open(PeopleDialog::Remove(
                        member.clone(),
                    ))));
                    ui.close();
                }
            } else {
                ui.colored_label(palette.muted, "Select role");
                for role in assignable_roles(actor) {
                    if ui
                        .selectable_label(role == member.role, role.label())
                        .clicked()
                    {
                        if role != member.role {
                            commands.push(Command::People(PeopleAction::Run(
                                PeopleOperation::SetRole(member.id.clone(), role),
                            )));
                        }
                        ui.close();
                    }
                }
            }
        });
}

fn assignable_roles(actor: Role) -> impl Iterator<Item = Role> {
    [Role::Admin, Role::Member, Role::Guest]
        .into_iter()
        .filter(move |role| actor.can_manage(*role))
}

fn render_status(ui: &mut egui::Ui, state: &PeopleState, palette: &Palette) {
    if let Some(status) = &state.status {
        match status {
            Ok(message) => ui.label(message),
            Err(error) => ui.colored_label(palette.danger, error),
        };
    }
}

pub(in crate::ui::dialogs) fn render_people_dialog(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let state = &view.settings.people;
    let Some(dialog) = &state.dialog else { return };
    let modal = egui::Modal::new(egui::Id::unique("people_dialog"))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(
                PEOPLE_DIALOG_WIDTH.min((ctx.viewport_rect().width() - 2.0 * SPACE_24).max(0.0)),
            );
            egui::ScrollArea::vertical()
                .max_height((ctx.viewport_rect().height() - 2.0 * SPACE_24).max(0.0))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading(match dialog {
                            PeopleDialog::Invite(_) => "Add members",
                            PeopleDialog::Remove(_) => "Remove guest?",
                        });
                    });
                    ui.add_space(SPACE_12);
                    ui.add_enabled_ui(!state.busy, |ui| match dialog {
                        PeopleDialog::Invite(draft) => {
                            invite_form(ui, view, draft, palette, commands)
                        }
                        PeopleDialog::Remove(member) => {
                            ui.label(format!(
                                "{} will lose access to this workspace and its pages.",
                                member.email
                            ));
                            ui.add_space(SPACE_16);
                            if ui
                                .button(egui::RichText::new("Remove guest").color(palette.danger))
                                .clicked()
                            {
                                commands.push(Command::People(PeopleAction::Run(
                                    PeopleOperation::Remove(member.id.clone()),
                                )));
                            }
                        }
                    });
                    render_status(ui, state, palette);
                    if state.busy {
                        ui.spinner();
                    }
                    ui.add_space(SPACE_8);
                    let label = if state.invitations.is_some() {
                        "Done"
                    } else {
                        "Cancel"
                    };
                    if ui
                        .add_enabled(
                            !state.busy,
                            egui::Button::new(label)
                                .min_size(egui::vec2(ui.available_width(), TAB_BUTTON_HEIGHT)),
                        )
                        .clicked()
                    {
                        commands.push(Command::People(PeopleAction::Close));
                    }
                });
        });
    if !state.busy && modal.should_close() {
        commands.push(Command::People(PeopleAction::Close));
    }
}

fn invite_form(
    ui: &mut egui::Ui,
    view: &ViewState,
    draft: &InviteDraft,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if let Some(results) = &view.settings.people.invitations {
        for (address, result) in results.iter() {
            ui.label(address);
            match result {
                Ok(invitation) => {
                    let status = if invitation.email_queued {
                        "Email queued"
                    } else if invitation.token.is_some() {
                        "Invitation created for manual delivery"
                    } else {
                        "Workspace access saved"
                    };
                    ui.colored_label(palette.muted, status);
                    if let Some(token) = &invitation.token
                        && action_button(
                            ui,
                            "Copy invitation token",
                            ButtonStyle::Small,
                            None,
                            palette,
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(token.clone());
                    }
                }
                Err(error) => {
                    ui.colored_label(palette.danger, error);
                }
            }
            ui.separator();
        }
        return;
    }
    let Some(actor) = view.settings.roster_role else {
        return;
    };
    let mut draft = draft.clone();
    let width = ui.available_width();
    let margin = egui::Margin::symmetric(SPACE_12 as i8, SPACE_6 as i8);
    ui.label("Enter email addresses separated by commas.");
    let addresses = ui.add(
        egui::TextEdit::singleline(&mut draft.addresses)
            .hint_text("Search names or emails")
            .desired_width(width)
            .margin(margin)
            .char_limit(5100),
    );
    let mut changed = addresses.changed();
    let (entered, term) = draft
        .addresses
        .rsplit_once(',')
        .unwrap_or(("", &draft.addresses));
    let term = term.trim().to_lowercase();
    {
        let already_selected = parse_invite_emails(entered);
        for person in view
            .sharing
            .members
            .iter()
            .filter(|person| actor.can_manage(person.role) && person.role == Role::Guest)
            .filter(|person| {
                person.name.to_lowercase().contains(&term)
                    || person.email.to_lowercase().contains(&term)
            })
            .filter(|person| {
                !already_selected
                    .iter()
                    .any(|email| email.eq_ignore_ascii_case(&person.email))
            })
            .take(5)
        {
            if ui
                .horizontal(|ui| {
                    avatar(ui, &person.name, "?", SPACE_24, palette);
                    let response =
                        action_button(ui, &person.email, ButtonStyle::Small, None, palette);
                    ui.colored_label(palette.muted, person.role.label());
                    response.clicked()
                })
                .inner
            {
                draft.addresses = if entered.is_empty() {
                    format!("{}, ", person.email)
                } else {
                    format!("{entered}, {}, ", person.email)
                };
                addresses.request_focus();
                changed = true;
                break;
            }
        }
    }
    ui.add_space(SPACE_12);
    ui.label("Select role");
    let previous_role = draft.role;
    egui::ComboBox::from_id_salt("invite_role")
        .width(width)
        .selected_text(draft.role.label())
        .show_ui(ui, |ui| {
            for role in assignable_roles(actor) {
                ui.selectable_value(&mut draft.role, role, role.label());
            }
        });
    changed |= previous_role != draft.role;
    ui.add_space(SPACE_12);
    ui.label("Message");
    changed |= ui
        .add(
            egui::TextEdit::multiline(&mut draft.message)
                .hint_text("Add a note to your invite")
                .desired_width(width)
                .margin(margin)
                .desired_rows(3)
                .char_limit(1000),
        )
        .changed();
    if changed {
        commands.push(Command::People(PeopleAction::Open(PeopleDialog::Invite(
            draft.clone(),
        ))));
    }
    ui.add_space(SPACE_16);
    let inputs = draft.invitations();
    if ui
        .add_enabled_ui(inputs.is_some(), |ui| {
            primary_button(
                ui,
                "Send invite",
                egui::vec2(width, TAB_BUTTON_HEIGHT),
                palette,
            )
        })
        .inner
        .clicked()
        && let Some(inputs) = inputs
    {
        commands.push(Command::People(PeopleAction::Run(PeopleOperation::Invite(
            inputs,
        ))));
    }
}
