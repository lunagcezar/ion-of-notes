//! First-run onboarding: “What is this space for?” (spec-027).

use crate::ui::constants as metrics;
use egui::{Align2, CornerRadius, FontId, Sense, Vec2};

use crate::i18n;

use super::super::commands::{Command, InitialWorkspaceChoice};
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::{ButtonStyle, action_button, popover_frame};

pub(crate) fn render_first_run_setup(
    ctx: &egui::Context,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    egui::Modal::new(egui::Id::unique("first_run_workspace"))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(
                (ctx.content_rect().width() - metrics::SPACE_40)
                    .clamp(metrics::SPACE_40, metrics::ONBOARDING_DIALOG_WIDTH),
            );
            ui.heading(i18n::t("startup_welcome"));
            ui.label(i18n::t("startup_workspace_description"));
            ui.add_space(metrics::SPACE_18);
            for (label, style, choice) in [
                (
                    "startup_local",
                    ButtonStyle::Primary,
                    InitialWorkspaceChoice::Local,
                ),
                (
                    "startup_server",
                    ButtonStyle::Small,
                    InitialWorkspaceChoice::SelfHosted,
                ),
                (
                    "startup_anonymous",
                    ButtonStyle::Small,
                    InitialWorkspaceChoice::Anonymous,
                ),
            ] {
                if action_button(ui, &i18n::t(label), style, None, palette).clicked() {
                    commands.push(Command::ChooseInitialWorkspace(choice));
                }
            }
            ui.label(i18n::t("startup_temporary_description"));
        });
}

fn choice(
    ui: &mut egui::Ui,
    icon: &str,
    title: &str,
    description: &str,
    command: Command,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), metrics::ONBOARDING_CHOICE_HEIGHT),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(metrics::POPOVER_RADIUS),
            palette.hover,
        );
    }
    ui.painter().text(
        rect.min + Vec2::new(metrics::ONBOARDING_ICON_X, metrics::ONBOARDING_ICON_Y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(metrics::FONT_ONBOARDING_ICON),
        palette.muted,
    );
    ui.painter().text(
        rect.min + Vec2::new(metrics::ONBOARDING_TEXT_X, metrics::ONBOARDING_TITLE_Y),
        Align2::LEFT_CENTER,
        title,
        strong_font(metrics::FONT_TEMPLATE_NAME),
        palette.text,
    );
    ui.painter().text(
        rect.min + Vec2::new(metrics::ONBOARDING_TEXT_X, metrics::ONBOARDING_DESC_Y),
        Align2::LEFT_CENTER,
        description,
        FontId::proportional(metrics::FONT_CAPTION),
        palette.muted,
    );
    if response.clicked() {
        commands.push(command);
    }
}

pub(crate) fn render_onboarding(
    ctx: &egui::Context,
    _view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    egui::Window::new("onboarding")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::ONBOARDING_DIALOG_WIDTH,
            metrics::ONBOARDING_DIALOG_HEIGHT,
        ))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(i18n::t("onboarding_title"))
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
                        commands.push(Command::CloseOnboarding);
                    }
                });
            });
            ui.add_space(metrics::SPACE_6);
            ui.label(
                egui::RichText::new(i18n::t("onboarding_subtitle"))
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
            );
            ui.add_space(metrics::SECTION_GAP);
            choice(
                ui,
                "🏢",
                &i18n::t("onboarding_work"),
                &i18n::t("onboarding_work_desc"),
                Command::CompleteOnboarding("work".to_string()),
                palette,
                commands,
            );
            ui.add_space(metrics::SPACE_8);
            choice(
                ui,
                "🏠",
                &i18n::t("onboarding_personal"),
                &i18n::t("onboarding_personal_desc"),
                Command::CompleteOnboarding("personal".to_string()),
                palette,
                commands,
            );
            ui.add_space(metrics::SPACE_8);
            choice(
                ui,
                "🎓",
                &i18n::t("onboarding_school"),
                &i18n::t("onboarding_school_desc"),
                Command::CompleteOnboarding("school".to_string()),
                palette,
                commands,
            );
            ui.add_space(metrics::SECTION_GAP);
            if ui.button(i18n::t("skip_for_now")).clicked() {
                commands.push(Command::CloseOnboarding);
            }
        });
}
