//! Recovery controls for a workspace whose local profile failed to open.

use std::path::Path;

use super::app::IonOfNotesApp;
use super::palette::Palette;
use super::widgets::{ButtonStyle, action_button};
use crate::app::desktop_session::DesktopStorageMode;
use crate::i18n::ui_text;

pub(super) enum RecoveryAction {
    Export,
    Retry,
    StartNewProfile,
}

pub(super) fn render_banner(
    ui: &mut egui::Ui,
    palette: &Palette,
    mode: &DesktopStorageMode,
    message: Option<&str>,
) -> Option<RecoveryAction> {
    let DesktopStorageMode::Temporary {
        reason,
        can_start_new_profile,
    } = mode
    else {
        return None;
    };
    let action = ui
        .horizontal_wrapped(|ui| {
            ui.colored_label(
                palette.danger,
                ui_text("Temporary workspace. Changes are only in memory."),
            )
            .on_hover_text(reason);
            if action_button(
                ui,
                &ui_text("Export recovery copy"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked()
            {
                Some(RecoveryAction::Export)
            } else if action_button(
                ui,
                &ui_text("Retry local storage"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked()
            {
                Some(RecoveryAction::Retry)
            } else if *can_start_new_profile
                && action_button(
                    ui,
                    &ui_text("Start a new local profile"),
                    ButtonStyle::Small,
                    None,
                    palette,
                )
                .on_hover_text(ui_text(
                    "Keep the existing database for recovery and start a separate profile.",
                ))
                .clicked()
            {
                Some(RecoveryAction::StartNewProfile)
            } else {
                None
            }
        })
        .inner;
    if *can_start_new_profile {
        ui.label(reason);
    }
    if let Some(message) = message {
        ui.label(message);
    }
    action
}

impl IonOfNotesApp {
    pub(in crate::ui) fn has_unexported_temporary_edits(&self) -> bool {
        self.recovery_baseline
            .as_ref()
            .is_some_and(|baseline| !baseline.diff(&self.workspace).is_empty())
    }

    /// Export the visible workspace to a new recovery file.
    pub fn export_recovery_copy_to(&mut self, path: &Path) -> std::io::Result<()> {
        self.desktop_session
            .export_recovery_copy(&self.workspace, path)?;
        if matches!(self.storage_mode, DesktopStorageMode::Temporary { .. }) {
            self.recovery_baseline = Some(self.workspace.clone());
        }
        self.recovery_message = Some(ui_text("Recovery copy exported."));
        self.shutdown.mark_recovery_exported();
        Ok(())
    }

    pub(super) fn apply_recovery_action(&mut self, action: RecoveryAction) {
        match action {
            RecoveryAction::Export => {
                let Some(path) = super::platform::save_file(
                    &[("Workspace JSON", &["json"])],
                    "workspace-recovery.json",
                ) else {
                    return;
                };
                if let Err(error) = self.export_recovery_copy_to(&path) {
                    tracing::warn!(%error, "recovery copy could not be exported");
                    self.recovery_message = Some(ui_text(
                        "Could not export the recovery copy. Choose a new file.",
                    ));
                }
            }
            RecoveryAction::Retry | RecoveryAction::StartNewProfile => {
                if self.has_unexported_temporary_edits() {
                    self.recovery_message = Some(ui_text(
                        "Export your temporary changes before retrying storage or connecting.",
                    ));
                    return;
                }
                if matches!(action, RecoveryAction::StartNewProfile) {
                    match self.desktop_session.start_new_local_profile() {
                        Ok(local) => self.install_local_session(local),
                        Err(error) => {
                            self.recovery_message = Some(format!(
                                "{} {error}",
                                ui_text("Could not start a new local profile.")
                            ));
                        }
                    }
                    return;
                }
                let local = self.desktop_session.open_local();
                if local.error.is_some() {
                    self.storage_mode = local.storage_mode();
                    self.recovery_message = Some(ui_text("Local storage is still unavailable."));
                } else {
                    self.install_local_session(local);
                }
            }
        }
    }
}
