//! Settings page: ai.

use crate::ui::constants as metrics;
use egui::{Color32, CornerRadius, Margin, Sense, Vec2};

use super::super::super::commands::Command;
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
use super::super::super::view::AiView;
use super::section_heading;
pub(in crate::ui::dialogs) fn render_ai_settings(
    ui: &mut egui::Ui,
    ai: &AiView,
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
            "connection" => {
                let checking = ai.checking;
                let label = if checking {
                    "Checking…".to_string()
                } else {
                    ai.status.clone()
                };
                ui.horizontal(|ui| {
                    let dot_color = if ai.connected && !checking {
                        palette.accent
                    } else {
                        palette.muted
                    };
                    let (dot, _) =
                        ui.allocate_exact_size(Vec2::splat(metrics::SPACE_10), Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), metrics::SPACE_4, dot_color);
                    ui.label(
                        egui::RichText::new(label)
                            .size(metrics::FONT_CAPTION)
                            .color(if ai.connected && !checking {
                                palette.text
                            } else {
                                palette.muted
                            }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("Refresh")).clicked() {
                            commands.push(Command::RefreshAiStatus);
                        }
                    });
                });
                ui.add_space(metrics::SECTION_GAP);
            }
            "endpoint" => {
                ui.label(
                    egui::RichText::new("Service endpoint (host:port on your network)")
                        .size(metrics::FONT_CAPTION)
                        .strong()
                        .color(palette.text),
                );
                ui.add_space(metrics::SPACE_6);
                let mut endpoint = ai.endpoint.clone();
                if ui
                    .add(
                        crate::ui::widgets::text_field(&mut endpoint)
                            .desired_width(f32::INFINITY)
                            .text_color(palette.text),
                    )
                    .changed()
                {
                    commands.push(Command::SetAiEndpoint(endpoint));
                }
                ui.add_space(metrics::SPACE_4);
                ui.label(
                    egui::RichText::new(
                        "Start Ollama (`ollama serve`) and point this at its port, or leave the default loopback. OLLAMA_HOST also works.",
                    )
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
                );
                ui.add_space(metrics::SPACE_16);
            }
            "model" => {
                ui.label(
                    egui::RichText::new("Model")
                        .size(metrics::FONT_CAPTION)
                        .strong()
                        .color(palette.text),
                );
                ui.add_space(metrics::SPACE_6);
                let mut model = ai.model.clone();
                if ui
                    .add(
                        crate::ui::widgets::text_field(&mut model)
                            .desired_width(f32::INFINITY)
                            .text_color(palette.text),
                    )
                    .changed()
                {
                    commands.push(Command::SetAiModel(model));
                }
                ui.add_space(metrics::SPACE_16);
            }
            "prefer_cli" => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(row.title)
                            .size(metrics::FONT_CAPTION)
                            .color(palette.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if ai.prefer_cli { "On" } else { "Off" };
                        if ui.add(egui::Button::new(label)).clicked() {
                            commands.push(Command::ToggleAiCli);
                        }
                    });
                });
                ui.add_space(metrics::SPACE_22);
            }
            "try_it" => {
                if ui.add(egui::Button::new("Ask a test question")).clicked() {
                    commands.push(Command::AskAi(
                        "Say hello in one short sentence.".to_string(),
                    ));
                }
                ui.add_space(metrics::SPACE_10);
                if ai.busy {
                    ui.label(
                        egui::RichText::new("Waiting for Ollama…")
                            .size(metrics::FONT_CAPTION)
                            .color(palette.accent),
                    );
                } else if let Some(answer) = &ai.answer {
                    egui::Frame::NONE
                        .fill(palette.callout)
                        .corner_radius(CornerRadius::same(metrics::MENU_ROW_RADIUS))
                        .inner_margin(Margin::same(metrics::SPACE_10 as i8))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(answer)
                                    .size(metrics::FONT_CAPTION)
                                    .color(palette.text),
                            );
                        });
                } else if let Some(error) = &ai.error {
                    ui.label(
                        egui::RichText::new(error)
                            .size(metrics::FONT_CAPTION)
                            .color(Color32::from_rgb(224, 108, 108)),
                    );
                }
                ui.add_space(metrics::SECTION_GAP);
            }
            "shortcut" => {
                ui.label(
                    egui::RichText::new(
                        "Shortcut: Shift+Ctrl+J opens the assistant. Ask anything from Search or ask.",
                    )
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
                );
                ui.add_space(metrics::SPACE_10);
            }
            _ => {}
        }
    }
}
