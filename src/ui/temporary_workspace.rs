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
}

pub(super) fn render_banner(
    ui: &mut egui::Ui,
    palette: &Palette,
    mode: &DesktopStorageMode,
    message: Option<&str>,
) -> Option<RecoveryAction> {
    let DesktopStorageMode::Temporary { reason } = mode else {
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
            } else {
                None
            }
        })
        .inner;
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
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("Workspace JSON", &["json"])
                    .set_file_name("workspace-recovery.json")
                    .save_file()
                else {
                    return;
                };
                if let Err(error) = self.export_recovery_copy_to(&path) {
                    tracing::warn!(%error, "recovery copy could not be exported");
                    self.recovery_message = Some(ui_text(
                        "Could not export the recovery copy. Choose a new file.",
                    ));
                }
            }
            RecoveryAction::Retry => {
                if self.has_unexported_temporary_edits() {
                    self.recovery_message = Some(ui_text(
                        "Export your temporary changes before retrying storage or connecting.",
                    ));
                    return;
                }
                let local = self.desktop_session.open_local();
                if let Some(error) = local.error {
                    self.storage_mode = DesktopStorageMode::Temporary {
                        reason: error.to_string(),
                    };
                    self.recovery_message = Some(ui_text("Local storage is still unavailable."));
                } else {
                    self.install_local_session(local);
                }
            }
        }
    }
}
