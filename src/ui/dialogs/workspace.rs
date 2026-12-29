//! Create/rename workspace dialog for the local workspace catalog (spec-058).

use crate::ui::constants as metrics;
use egui::{Align2, Vec2};

use super::super::commands::{Command, WorkspaceDialogMode};
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::super::widgets::{ButtonStyle, action_button, labeled_icon_button, popover_frame};
use crate::ui::icons::draw_close;

pub(in crate::ui::dialogs) fn workspace_icon_picker(
    ui: &mut egui::Ui,
    name: &str,
    icon: &str,
    draft: Option<&crate::model::ImageAsset>,
    palette: &Palette,
    on_upload: impl FnOnce(),
) -> Option<String> {
    use crate::ui::{emoji_categories::EmojiCategory, emoji_picker::picker_content, icons};
    let label = crate::i18n::ui_text("Workspace icon");
    let preview = icons::page_icon_letter(icon, name);
    let button = crate::ui::widgets::labeled_icon_button(
        ui,
        metrics::SPACE_36,
        &label,
        palette,
        |painter, rect, _| {
            let rect = rect.shrink(metrics::SPACE_4);
            if !draft.is_some_and(|asset| crate::ui::image_asset::paint(painter, rect, asset)) {
                icons::draw_page_icon(painter, rect, &preview, palette, false);
            }
        },
    );
    let width = metrics::WORKSPACE_EMOJI_PICKER_WIDTH;
    egui::Popup::menu(&button)
        .align(egui::RectAlign::BOTTOM_END)
        .width(width)
        .frame(popover_frame(palette))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(width);
            if action_button(
                ui,
                &crate::i18n::ui_text("Upload image…"),
                ButtonStyle::Small,
                None,
                palette,
            )
            .clicked()
            {
                on_upload();
                ui.close();
            }
            ui.separator();
            let id = button.id.with("filter");
            let mut query = ui
                .data(|data| data.get_temp::<String>(id))
                .unwrap_or_default();
            let output = picker_content(
                ui,
                &mut query,
                Some(icon),
                &[],
                &[],
                EmojiCategory::People,
                metrics::WORKSPACE_EMOJI_PICKER_HEIGHT,
                palette,
                false,
            );
            ui.data_mut(|data| data.insert_temp(id, query));
            if output.picked.is_some() {
                ui.close();
            }
            output.picked
        })
        .and_then(|response| response.inner)
}

pub(crate) fn render_workspace_dialog(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(mode) = view.workspace_dialog else {
        return;
    };
    let picker_open = egui::Popup::is_any_open(ctx);
    if !picker_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        commands.push(Command::CloseWorkspaceDialog);
        return;
    }
    let title = match mode {
        WorkspaceDialogMode::Create => "Create workspace",
        WorkspaceDialogMode::Rename => "Rename workspace",
    };
    let action = match mode {
        WorkspaceDialogMode::Create => "Create",
        WorkspaceDialogMode::Rename => "Save",
    };
    let resp = egui::Window::new("workspace_dialog")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::WORKSPACE_DIALOG_WIDTH,
            metrics::WORKSPACE_DIALOG_HEIGHT,
        ))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(strong_font(metrics::FONT_SUBTITLE))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if labeled_icon_button(
                        ui,
                        metrics::SPACE_22,
                        &crate::i18n::ui_text("Close"),
                        palette,
                        draw_close,
                    )
                    .clicked()
                    {
                        commands.push(Command::CloseWorkspaceDialog);
                    }
                });
            });
            ui.add_space(metrics::SPACE_8);
            ui.label(
                egui::RichText::new("Name")
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
            );
            let mut name = view.workspace_name.clone();
            if ui
                .add(
                    crate::ui::widgets::text_field(&mut name)
                        .desired_width(f32::INFINITY)
                        .hint_text("Workspace name")
                        .text_color(palette.text),
                )
                .changed()
            {
                commands.push(Command::SetWorkspaceName(name));
            }
            ui.add_space(metrics::SPACE_8);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::ui_text("Workspace icon"))
                        .size(metrics::FONT_MICRO)
                        .color(palette.muted),
                );
                if let Some(icon) = workspace_icon_picker(
                    ui,
                    &view.workspace_name,
                    &view.workspace_icon,
                    view.workspace_icon_asset.as_deref(),
                    palette,
                    || commands.push(Command::PickWorkspaceIcon { dialog: true }),
                ) {
                    commands.push(Command::SetWorkspaceIcon(icon));
                }
            });
            if matches!(mode, WorkspaceDialogMode::Create) {
                let mut encrypted = view.workspace_create_e2ee;
                if crate::ui::widgets::checkbox(
                    ui,
                    &mut encrypted,
                    &crate::i18n::ui_text("End-to-end encrypted workspace"),
                    palette,
                )
                .changed()
                {
                    commands.push(Command::SetWorkspaceCreateE2ee(encrypted));
                }
                ui.label(
                    egui::RichText::new(crate::i18n::ui_text(
                        "Desktop-only encryption; the recovery key is shown once after creation.",
                    ))
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
                );
            }
            if let Some(error) = &view.page_status {
                ui.colored_label(palette.danger, error);
            }
            ui.add_space(metrics::SECTION_GAP);
            ui.horizontal(|ui| {
                if action_button(ui, action, ButtonStyle::Primary, None, palette).clicked()
                    && !view.workspace_name.trim().is_empty()
                {
                    commands.push(Command::ConfirmWorkspaceDialog);
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Cancel")
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    commands.push(Command::CloseWorkspaceDialog);
                }
            });
        });
    if let Some(inner) = resp
        && !picker_open
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseWorkspaceDialog);
    }
}
