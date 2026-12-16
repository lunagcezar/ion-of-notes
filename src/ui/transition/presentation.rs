//! Shared presentation for waiting, delayed and recovery states.

use egui::Ui;

use super::super::constants::SPACE_24;
use super::super::palette::Palette;
use super::super::widgets::{ButtonStyle, action_button};
use crate::i18n::{t_arg, ui_text};

pub(super) enum DelayedChoice {
    None,
    KeepWaiting,
    Export,
    CloseAfter,
}

pub(super) enum WorkerStoppedChoice {
    None,
    Export,
    Reopen,
    Close,
}

pub(super) enum TemporaryDiscardChoice {
    None,
    KeepEditing,
    Export,
    Discard,
}

pub(super) enum FailedChoice {
    None,
    KeepEditing,
    RetryCatalog,
}

fn recovery_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .inner_margin(egui::Margin::symmetric(SPACE_24 as i8, SPACE_24 as i8))
}

pub(super) fn render_delayed(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    elapsed_seconds: u64,
    closing: bool,
) -> DelayedChoice {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.heading(ui_text("This operation is taking longer than expected."));
            ui.label(ui_text(label));
            ui.label(t_arg(
                "elapsed_seconds",
                "seconds",
                &elapsed_seconds.to_string(),
            ));
            if closing {
                ui.label(ui_text(
                    "The window will close after the operation finishes.",
                ));
            }
            let keep = action_button(
                ui,
                &ui_text("Keep waiting"),
                ButtonStyle::Primary,
                None,
                palette,
            )
            .clicked();
            let export = action_button(
                ui,
                &ui_text("Export recovery copy"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked();
            let close_after = !closing
                && action_button(
                    ui,
                    &ui_text("Close after this operation"),
                    ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked();
            if keep {
                DelayedChoice::KeepWaiting
            } else if export {
                DelayedChoice::Export
            } else if close_after {
                DelayedChoice::CloseAfter
            } else {
                DelayedChoice::None
            }
        })
        .inner
}

pub(super) fn render_progress(ui: &mut Ui, palette: &Palette, label: &str) {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.spinner();
            ui.label(ui_text(label));
        });
}

pub(super) fn render_worker_stopped(
    ui: &mut Ui,
    palette: &Palette,
    detail: Option<&str>,
    unsaved: bool,
    exported: bool,
) -> WorkerStoppedChoice {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.heading(ui_text("The workspace operation worker stopped."));
            if let Some(detail) = detail {
                ui.colored_label(palette.danger, detail);
            }
            ui.label(ui_text(
                "Export a recovery copy of the visible draft before reopening or closing.",
            ));
            let export = action_button(
                ui,
                &ui_text("Export recovery copy"),
                ButtonStyle::Primary,
                None,
                palette,
            )
            .clicked();
            let reopen = action_button(
                ui,
                &ui_text("Reopen profile"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked();
            let (close_label, close_style) = if unsaved && !exported {
                ("Close and discard unsaved changes", ButtonStyle::Danger)
            } else {
                ("Close", ButtonStyle::Small)
            };
            let close =
                action_button(ui, &ui_text(close_label), close_style, None, palette).clicked();
            if export {
                WorkerStoppedChoice::Export
            } else if reopen {
                WorkerStoppedChoice::Reopen
            } else if close {
                WorkerStoppedChoice::Close
            } else {
                WorkerStoppedChoice::None
            }
        })
        .inner
}

pub(super) fn render_temporary_discard(ui: &mut Ui, palette: &Palette) -> TemporaryDiscardChoice {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.heading(ui_text("Temporary changes will be lost."));
            let keep = action_button(
                ui,
                &ui_text("Keep editing"),
                ButtonStyle::Primary,
                None,
                palette,
            )
            .clicked();
            let export = action_button(
                ui,
                &ui_text("Export recovery copy"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked();
            let discard = action_button(
                ui,
                &ui_text("Close and discard temporary changes"),
                ButtonStyle::Danger,
                None,
                palette,
            )
            .clicked();
            if keep {
                TemporaryDiscardChoice::KeepEditing
            } else if export {
                TemporaryDiscardChoice::Export
            } else if discard {
                TemporaryDiscardChoice::Discard
            } else {
                TemporaryDiscardChoice::None
            }
        })
        .inner
}

pub(super) fn render_failed(
    ui: &mut Ui,
    palette: &Palette,
    detail: &str,
    catalog_error: bool,
) -> FailedChoice {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.heading(ui_text("Could not finish saving."));
            ui.colored_label(palette.danger, detail);
            let keep = action_button(
                ui,
                &ui_text("Keep editing"),
                ButtonStyle::Primary,
                None,
                palette,
            )
            .clicked();
            let retry = catalog_error
                && action_button(
                    ui,
                    &ui_text("Retry catalog save"),
                    ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked();
            if keep {
                FailedChoice::KeepEditing
            } else if retry {
                FailedChoice::RetryCatalog
            } else {
                FailedChoice::None
            }
        })
        .inner
}

pub(super) fn render_waiting(ui: &mut Ui, palette: &Palette, label: &str) {
    egui::CentralPanel::default()
        .frame(recovery_frame(palette))
        .show(ui, |ui| {
            ui.label(ui_text(label));
        });
}
