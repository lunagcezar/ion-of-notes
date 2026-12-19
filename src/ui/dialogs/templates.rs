//! Starter template library (spec-027).

use crate::ui::constants as metrics;
use egui::{Align2, CornerRadius, Margin, Sense, Vec2};

use crate::i18n;
use crate::templates;

use super::super::commands::Command;
use super::super::icons::draw_glyph_centered;
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::{popover_frame, primary_button_auto};

pub(crate) fn render_templates(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    egui::Window::new("template_library")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::TEMPLATE_DIALOG_WIDTH,
            metrics::TEMPLATE_DIALOG_HEIGHT,
        ))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(i18n::t("template_library"))
                        .font(strong_font(metrics::FONT_DIALOG_TITLE))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(metrics::FONT_CLOSE)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::CloseTemplates);
                    }
                });
            });
            ui.add_space(metrics::SPACE_10);
            let query_id = egui::Id::unique("template_search_query");
            let mut query = ctx
                .data(|data| data.get_temp::<String>(query_id))
                .unwrap_or_default();
            let search = ui.add(
                crate::ui::widgets::text_field(&mut query)
                    .hint_text(i18n::ui_text("Search templates")),
            );
            if search.changed() {
                ctx.data_mut(|data| data.insert_temp(query_id, query.clone()));
            }
            ui.horizontal(|ui| {
                if ui
                    .add(primary_button_auto(
                        &i18n::ui_text("Save current page as template"),
                        palette,
                    ))
                    .clicked()
                {
                    commands.push(Command::SaveCurrentPageAsTemplate);
                }
            });
            let matches_query = |name: &str, description: &str| {
                let q = query.trim().to_lowercase();
                q.is_empty()
                    || name.to_lowercase().contains(&q)
                    || description.to_lowercase().contains(&q)
            };
            ui.separator();
            ui.add_space(metrics::SPACE_10);
            crate::ui::autoscroll::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut custom = view.custom_templates.clone();
                    custom.sort_by_key(|template| template.name.to_lowercase());
                    for template in &custom {
                        if !matches_query(&template.name, &template.description) {
                            continue;
                        }
                        egui::Frame::NONE
                            .fill(palette.callout)
                            .corner_radius(CornerRadius::same(metrics::POPOVER_RADIUS))
                            .inner_margin(Margin::same(metrics::DIALOG_PADDING as i8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(&template.name)
                                                .font(strong_font(metrics::FONT_TEMPLATE_NAME))
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            egui::RichText::new(&template.description)
                                                .size(metrics::FONT_CAPTION)
                                                .color(palette.muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(primary_button_auto(
                                                    &i18n::t("use_template"),
                                                    palette,
                                                ))
                                                .clicked()
                                            {
                                                commands.push(Command::ApplyCustomTemplate(
                                                    template.id.clone(),
                                                ));
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(i18n::ui_text(
                                                            "Delete",
                                                        ))
                                                        .color(palette.danger),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                commands.push(Command::DeleteCustomTemplate(
                                                    template.id.clone(),
                                                ));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(metrics::SPACE_8);
                    }
                    for template in templates::catalog() {
                        if !matches_query(template.name, template.description) {
                            continue;
                        }
                        egui::Frame::NONE
                            .fill(palette.callout)
                            .corner_radius(CornerRadius::same(metrics::POPOVER_RADIUS))
                            .inner_margin(Margin::same(metrics::DIALOG_PADDING as i8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(metrics::TEMPLATE_ICON_WELL),
                                        Sense::hover(),
                                    );
                                    draw_glyph_centered(
                                        ui.painter(),
                                        icon_rect,
                                        template.icon,
                                        metrics::TEMPLATE_ICON_SIZE,
                                        palette.muted,
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(template.name)
                                                .font(strong_font(metrics::FONT_TEMPLATE_NAME))
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            egui::RichText::new(template.description)
                                                .size(metrics::FONT_CAPTION)
                                                .color(palette.muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(primary_button_auto(
                                                    &i18n::t("use_template"),
                                                    palette,
                                                ))
                                                .clicked()
                                            {
                                                commands.push(Command::ApplyTemplate(
                                                    template.id.to_string(),
                                                ));
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(metrics::SPACE_8);
                    }
                });
        });
}
