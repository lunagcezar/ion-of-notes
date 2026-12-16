//! Connection and model settings for the desktop assistant.

use crate::ai_provider::{AiProgress, AiProvider};
use crate::i18n::ui_text;
use crate::ui::commands::AiCommand;
use crate::ui::commands::Command;
use crate::ui::constants as metrics;
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::view::AiView;
use crate::ui::widgets::{ButtonStyle, action_button, input_field, select_option, select_popup};

use super::controls::{setting_row, setting_switch};
use super::section_heading;

pub(in crate::ui::dialogs) fn render_ai_settings(
    ui: &mut egui::Ui,
    ai: &AiView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    let mut section = "";
    for row in rows {
        if row.id == "prefer_cli" && ai.provider != AiProvider::Ollama {
            continue;
        }
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        match row.id {
            "provider" => {
                setting_row(ui, row.title, row.description, palette, |ui| {
                    select_popup(ui, ai.provider.label(), None, palette, |ui| {
                        for provider in AiProvider::ALL {
                            if select_option(ui, provider.label(), provider == ai.provider, palette)
                                && provider != ai.provider
                            {
                                commands.push(Command::Ai(AiCommand::SetAiProvider(provider)));
                            }
                        }
                    });
                });
            }
            "connection" => {
                let status = if ai.checking {
                    ui_text("Checking…")
                } else if ai.status.is_empty() {
                    ui_text("Refresh to discover models.")
                } else {
                    ai.status.to_owned()
                };
                setting_row(ui, row.title, &status, palette, |ui| {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(
                            egui::Vec2::splat(metrics::SPACE_10),
                            egui::Sense::hover(),
                        );
                        let color = if ai.connected {
                            palette.accent
                        } else {
                            palette.muted
                        };
                        ui.painter()
                            .circle_filled(dot.center(), metrics::SPACE_4, color);
                        let refresh = ui
                            .add_enabled_ui(!ai.checking, |ui| {
                                action_button(
                                    ui,
                                    &ui_text("Refresh"),
                                    ButtonStyle::Small,
                                    None,
                                    palette,
                                )
                            })
                            .inner;
                        if refresh.clicked() {
                            commands.push(Command::Ai(AiCommand::RefreshAiStatus));
                        }
                    });
                });
            }
            "endpoint" => {
                ui.label(ui_text(row.title));
                let mut endpoint = ai.endpoint.to_owned();
                if input_field(
                    ui,
                    &mut endpoint,
                    &ui_text(row.description),
                    ui.available_width(),
                    false,
                    512,
                    palette,
                )
                .changed()
                {
                    commands.push(Command::Ai(AiCommand::SetAiEndpoint(endpoint)));
                }
                ui.add_space(metrics::SPACE_16);
            }
            "model" => {
                if ai.models.is_empty() {
                    let message = if ai.checking {
                        "Checking available models…"
                    } else {
                        "No models detected. Test questions are unavailable."
                    };
                    setting_row(ui, row.title, message, palette, |_| {});
                } else {
                    setting_row(ui, row.title, row.description, palette, |ui| {
                        select_popup(ui, ai.model, Some(180.0), palette, |ui| {
                            crate::ui::autoscroll::ScrollArea::vertical()
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    for model in ai.models {
                                        if select_option(ui, model, model == ai.model, palette) {
                                            commands.push(Command::Ai(AiCommand::SetAiModel(
                                                model.clone(),
                                            )));
                                        }
                                    }
                                });
                        });
                    });
                }
            }
            "prefer_cli" => {
                if setting_row(ui, row.title, row.description, palette, |ui| {
                    setting_switch(ui, row, ai.prefer_cli, palette)
                }) {
                    commands.push(Command::Ai(AiCommand::ToggleAiCli));
                }
            }
            "try_it" => {
                let ask = ui
                    .add_enabled_ui(ai.can_test, |ui| {
                        ui.horizontal(|ui| {
                            action_button(
                                ui,
                                &ui_text(row.title),
                                ButtonStyle::Primary,
                                None,
                                palette,
                            )
                        })
                        .inner
                    })
                    .inner;
                if ask.clicked() {
                    commands.push(Command::Ai(AiCommand::AskAi(
                        "Say hello in one short sentence.".to_owned(),
                    )));
                }
                ui.add_space(metrics::SPACE_10);
                if let Some(progress) = ai.progress {
                    let message = match progress {
                        AiProgress::Preparing => "Preparing the test request…",
                        AiProgress::LoadingModel => "Loading the model…",
                        AiProgress::WaitingForResponse => {
                            "Waiting for the model or prompt processing…"
                        }
                        AiProgress::Generating => "Generating the answer…",
                    };
                    ui.colored_label(palette.accent, ui_text(message));
                } else if let Some(answer) = ai.answer {
                    egui::Frame::new()
                        .fill(palette.callout)
                        .corner_radius(metrics::MENU_ROW_RADIUS)
                        .inner_margin(metrics::SPACE_10 as i8)
                        .show(ui, |ui| ui.label(answer));
                } else if let Some(error) = ai.error {
                    ui.colored_label(palette.danger, error);
                }
                ui.add_space(metrics::SECTION_GAP);
            }
            "shortcut" => {
                ui.weak(ui_text(row.description));
            }
            _ => {}
        }
    }
}
