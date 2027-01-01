//! Conventional workspace conflict comparison and explicit resolution surface
//! (spec 0827). Rendering is pure: every action is emitted as a `Command`.

use crate::i18n::t;
use crate::model::{ConfirmationConflictContext, Workspace, WorkspaceConflict};
use crate::ui::commands::Command;
use crate::ui::constants::{FONT_ROW, SPACE_8, SPACE_12, SPACE_16};
use crate::ui::palette::Palette;

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn render_workspace_conflicts(
    ui: &mut egui::Ui,
    conflicts: &[WorkspaceConflict],
    context: Option<&ConfirmationConflictContext>,
    draft: &Workspace,
    compare: bool,
    confirm_remote: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(context) = context else {
        return;
    };
    egui::Frame::NONE
        .fill(palette.hover)
        .inner_margin(SPACE_16 as i8)
        .show(ui, |ui| {
            ui.heading(t("ui_workspace_conflict_heading"));
            ui.label(t("ui_workspace_conflict_summary"));
            ui.horizontal_wrapped(|ui| {
                let compare_label = if compare {
                    t("ui_workspace_conflict_hide_compare")
                } else {
                    t("ui_workspace_conflict_compare")
                };
                if ui.button(compare_label).clicked() {
                    commands.push(Command::ToggleWorkspaceConflictCompare);
                }
                if ui.button(t("ui_workspace_conflict_keep_local")).clicked() {
                    commands.push(Command::ResolveWorkspaceConflict(
                        crate::model::ConflictResolution::KeepLocal,
                    ));
                }
                if ui.button(t("ui_workspace_conflict_save_copy")).clicked() {
                    commands.push(Command::ResolveWorkspaceConflict(
                        crate::model::ConflictResolution::SaveAsCopy,
                    ));
                }
                if ui
                    .add_enabled(
                        !confirm_remote,
                        egui::Button::new(t("ui_workspace_conflict_keep_remote")),
                    )
                    .clicked()
                {
                    commands.push(Command::RequestRemoteWorkspaceConflict);
                }
            });
            if confirm_remote {
                ui.label(t("ui_workspace_conflict_remote_confirm"));
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(t("ui_workspace_conflict_confirm_remote"))
                        .clicked()
                    {
                        commands.push(Command::ConfirmRemoteWorkspaceConflict);
                    }
                    if ui.button(t("ui_workspace_conflict_cancel")).clicked() {
                        commands.push(Command::CancelRemoteWorkspaceConflict);
                    }
                });
            }
            if compare {
                ui.add_space(SPACE_8);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(t("ui_workspace_conflict_local_heading"));
                    ui.label("↔");
                    ui.strong(t("ui_workspace_conflict_remote_heading"));
                });
                for conflict in conflicts {
                    let (label, local, remote) =
                        conflict_values(conflict, draft, &context.local, &context.remote);
                    ui.add_space(SPACE_8);
                    ui.strong(label);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(local).size(FONT_ROW));
                        ui.label("↔");
                        ui.label(egui::RichText::new(remote).size(FONT_ROW));
                    });
                }
                ui.add_space(SPACE_12);
            }
        });
}

pub(in crate::ui) fn conflict_values(
    conflict: &WorkspaceConflict,
    draft: &Workspace,
    local: &Workspace,
    remote: &Workspace,
) -> (String, String, String) {
    let label = format!("{} — {}", conflict.resource, conflict.field);
    let deleted = t("ui_workspace_conflict_deleted");
    if conflict.resource == "workspace" {
        let local_value = match conflict.field.as_str() {
            "name" => local.name.clone(),
            _ => t("ui_workspace_conflict_unchanged"),
        };
        let remote_value = match conflict.field.as_str() {
            "name" => remote.name.clone(),
            _ => t("ui_workspace_conflict_unchanged"),
        };
        return (label, local_value, remote_value);
    }
    if conflict.resource == "workspace.pages" && conflict.field == "order" {
        let order = |workspace: &Workspace| {
            workspace
                .pages
                .iter()
                .map(|page| page.title.clone())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        return (label, order(local), order(remote));
    }
    if let Some(id) = conflict.resource.strip_prefix("page.") {
        if conflict.field == "deleted" || conflict.field == "created" {
            let describe = |workspace: &Workspace| {
                workspace
                    .page(id)
                    .map(|page| page.title.clone())
                    .unwrap_or_else(|| deleted.clone())
            };
            return (label, describe(local), describe(remote));
        }
        if let Some(block_id) = conflict.field.strip_prefix("block.") {
            let block_id = block_id.strip_suffix(":deleted").unwrap_or(block_id);
            let describe = |workspace: &Workspace| {
                workspace
                    .block(block_id)
                    .map(|block| block.text.clone())
                    .unwrap_or_else(|| deleted.clone())
            };
            return (label, describe(&draft.clone()), describe(remote));
        }
        let describe = |workspace: &Workspace| {
            workspace
                .page(id)
                .map(|page| page.title.clone())
                .unwrap_or_else(|| deleted.clone())
        };
        return (label, describe(local), describe(remote));
    }
    (
        label,
        t("ui_workspace_conflict_unchanged"),
        t("ui_workspace_conflict_unchanged"),
    )
}
