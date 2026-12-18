//! Searchable actions for the block targeted by the editor gutter.

use crate::ui::{
    block_selection::turn_into_kinds,
    commands::Command,
    constants::{FONT_CAPTION, POPOVER_SIDEBAR_WIDTH, SPACE_6},
    palette::{Palette, TEXT_COLOR_NAMES},
    widgets::{input_field, menu_button, popover_frame},
};
use crate::{i18n, model::Block};

fn search_id(block: &str) -> egui::Id {
    egui::Id::unique(("block_actions_search", block))
}

pub(in crate::ui) fn clear_search(ctx: &egui::Context, block: &str) {
    ctx.data_mut(|data| data.remove::<String>(search_id(block)));
}

pub(in crate::ui) fn render(
    ctx: &egui::Context,
    block: &Block,
    anchor: egui::Pos2,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let id = search_id(&block.id);
    let previous = ctx.data(|data| data.get_temp::<String>(id));
    let focus = previous.is_none();
    let mut query = previous.unwrap_or_default();
    let mut open = true;
    egui::Popup::new(
        id.with("popup"),
        ctx.clone(),
        anchor,
        egui::LayerId::background(),
    )
    .kind(egui::PopupKind::Menu)
    .width(POPOVER_SIDEBAR_WIDTH)
    .open_bool(&mut open)
    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
    .frame(popover_frame(palette))
    .show(|ui| {
        let response = input_field(
            ui,
            &mut query,
            &i18n::ui_text("Search actions"),
            ui.available_width(),
            false,
            100,
            palette,
        );
        if focus {
            response.request_focus();
        }
        ui.add_space(SPACE_6);
        let needle = query.trim().to_lowercase();
        let found = |label: &str| label.to_lowercase().contains(&needle);
        let mut picked = None;
        crate::ui::autoscroll::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() * 0.6).min(430.0))
            .show(ui, |ui| {
                if needle.is_empty() {
                    ui.label(
                        egui::RichText::new(i18n::ui_text(block.kind.label()))
                            .size(FONT_CAPTION)
                            .color(palette.muted),
                    );
                    let type_menu = menu_button(ui, &i18n::t("change_block_type"), "›", palette);
                    egui::containers::menu::SubMenu::new().show(ui, &type_menu, |ui| {
                        ui.set_min_width(150.0);
                        types(ui, block, palette, &found, &mut picked);
                    });
                    let color_menu = menu_button(ui, &i18n::ui_text("Block color"), "›", palette);
                    egui::containers::menu::SubMenu::new().show(ui, &color_menu, |ui| {
                        ui.set_min_width(180.0);
                        crate::ui::autoscroll::ScrollArea::vertical()
                            .max_height(380.0)
                            .show(ui, |ui| {
                                colors(ui, block, palette, &found, &mut picked);
                            });
                    });
                    ui.separator();
                }
                let mut has_match = false;
                for (key, action) in [
                    ("duplicate", Command::DuplicateBlock(block.id.clone())),
                    ("comment", Command::OpenBlockComments(block.id.clone())),
                    ("delete", Command::DeleteBlock(block.id.clone())),
                ] {
                    let label = i18n::t(key);
                    if found(&label) {
                        has_match = true;
                        if menu_button(ui, &label, "", palette).clicked() {
                            picked = Some(action);
                        }
                    }
                }
                if !needle.is_empty() {
                    has_match |= types(ui, block, palette, &found, &mut picked);
                    has_match |= colors(ui, block, palette, &found, &mut picked);
                    if !has_match {
                        ui.label(i18n::ui_text("No matching actions"));
                    }
                }
            });
        if let Some(action) = picked {
            commands.push(action);
            ui.close();
        }
    });
    ctx.data_mut(|data| data.insert_temp(id, query));
    if !open {
        commands.push(Command::CloseSlash);
    }
}

fn types(
    ui: &mut egui::Ui,
    block: &Block,
    palette: &Palette,
    found: impl Fn(&str) -> bool,
    picked: &mut Option<Command>,
) -> bool {
    let mut matched = false;
    for &kind in turn_into_kinds() {
        let label = i18n::ui_text(kind.label());
        if found(&label) {
            matched = true;
            let mark = if kind == block.kind { "✓" } else { "" };
            if menu_button(ui, &label, mark, palette).clicked() {
                *picked = Some(Command::SetBlockKind(block.id.clone(), kind));
            }
        }
    }
    matched
}

fn colors(
    ui: &mut egui::Ui,
    block: &Block,
    palette: &Palette,
    found: impl Fn(&str) -> bool,
    picked: &mut Option<Command>,
) -> bool {
    let mut matched = false;
    for (background, current, suffix) in [
        (false, block.colors.foreground.as_deref(), "text"),
        (true, block.colors.background.as_deref(), "background"),
    ] {
        let mut heading_shown = false;
        for &color in TEXT_COLOR_NAMES {
            let label = i18n::ui_text(&format!(
                "{}{} {suffix}",
                color[..1].to_uppercase(),
                &color[1..]
            ));
            if found(&label) {
                matched = true;
                if !heading_shown {
                    ui.label(
                        egui::RichText::new(i18n::ui_text(if background {
                            "Background color"
                        } else {
                            "Text color"
                        }))
                        .size(FONT_CAPTION)
                        .color(palette.muted),
                    );
                    heading_shown = true;
                }
                let mark = if current.unwrap_or("default") == color {
                    "✓"
                } else {
                    ""
                };
                let response = menu_button(ui, &label, mark, palette);
                ui.painter().circle_filled(
                    egui::pos2(response.rect.right() - 26.0, response.rect.center().y),
                    4.0,
                    crate::ui::palette::text_color(color, palette.dark),
                );
                if response.clicked() {
                    *picked = Some(Command::SetBlockColor {
                        block: block.id.clone(),
                        color: color.into(),
                        background,
                    });
                }
            }
        }
    }
    matched
}
