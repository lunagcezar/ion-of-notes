//! Image block geometry and centered resize handles.

use egui::{Color32, Pos2, Rect, Sense, Vec2};
use egui_material_icons::icons::{
    ICON_CHAT_BUBBLE, ICON_CROP, ICON_MORE_HORIZ, ICON_OPEN_IN_FULL, ICON_SUBTITLES,
};

use super::ContentView;
use crate::{
    i18n,
    model::{Block, ImageBlock},
    ui::{
        commands::Command,
        constants::{FONT_CAPTION, SPACE_4, SPACE_6, SPACE_24},
        icons::draw_material_icon,
        image_asset,
        image_viewer::image_uv,
        palette::Palette,
        widgets::{
            input_field, labeled_icon_button, menu_button, menu_popup, popover_frame_compact,
        },
    },
};

pub(super) fn render(
    ui: &mut egui::Ui,
    block: &mut Block,
    view: &ContentView,
    content_width: f32,
    editable: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let page = view.current_page.as_str();
    let Some(ImageBlock {
        asset,
        width_percent,
        crop,
    }) = &block.image
    else {
        ui.label(i18n::t("image_drop_unreadable"));
        return;
    };
    let preview_id = ui.make_persistent_id(("image_resize", &block.id));
    let preview = ui.data(|data| data.get_temp::<u8>(preview_id));
    let scale = f32::from(preview.unwrap_or(*width_percent).clamp(10, 100)) / 100.0;
    let width = content_width * scale;
    let uv = image_uv(*crop);
    let aspect =
        (asset.width.max(1) as f32 * uv.width()) / (asset.height.max(1) as f32 * uv.height());
    let (row, _) = ui.allocate_exact_size(Vec2::new(content_width, width / aspect), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::new(width, row.height()));
    if view.open_comment_block.as_deref() == Some(&block.id) {
        ui.data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("block_comment_anchor", block.id.as_str())),
                rect,
            )
        });
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if let Ok(texture) = image_asset::texture(ui.ctx(), asset) {
        painter.image(texture.id(), rect, uv, Color32::WHITE);
    } else {
        painter.rect_filled(rect, 0, palette.hover);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            i18n::t("image_drop_unreadable"),
            egui::FontId::proportional(crate::ui::constants::FONT_ROW),
            palette.muted,
        );
    }
    let image_response = ui.interact(rect, preview_id.with("image"), Sense::click());
    image_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, i18n::t("image_expand"))
    });
    crate::ui::widgets::paint_focus_outline(ui, &image_response, egui::CornerRadius::ZERO, palette);
    if image_response.clicked() {
        commands.push(Command::OpenImageViewer {
            page: page.into(),
            block: block.id.clone(),
            crop: false,
        });
    }
    if editable {
        for (side, x) in [
            (-1.0_f32, rect.left() + SPACE_6),
            (1.0, rect.right() - SPACE_6),
        ] {
            let grip = Rect::from_center_size(
                Pos2::new(x, rect.center().y),
                Vec2::new(12.0, rect.height().min(48.0)),
            );
            let response = ui
                .interact(
                    grip,
                    preview_id.with(side.is_sign_positive()),
                    Sense::drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if ui.rect_contains_pointer(rect) || response.dragged() {
                ui.painter().rect_filled(
                    grip.shrink2(Vec2::new(4.0, 0.0)),
                    2,
                    Color32::from_white_alpha(210),
                );
            }
            if (response.dragged() || response.drag_stopped())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let percent = (200.0 * side * (pointer.x - row.center().x) / content_width.max(1.0))
                    .round()
                    .clamp(10.0, 100.0) as u8;
                if response.drag_stopped() {
                    ui.data_mut(|data| data.remove::<u8>(preview_id));
                    commands.push(Command::ResizeImageBlock {
                        page: page.into(),
                        block: block.id.clone(),
                        width_percent: percent,
                    });
                } else {
                    ui.data_mut(|data| data.insert_temp(preview_id, percent));
                }
                ui.ctx().request_repaint();
            } else if preview.is_some() && !ui.input(|input| input.pointer.primary_down()) {
                ui.data_mut(|data| data.remove::<u8>(preview_id));
            }
        }
    }
    let caption_id = preview_id.with("caption");
    let focused_actions = preview_id.with("action_focus");
    let toolbar_has_focus = ui
        .data(|data| data.get_temp::<Vec<egui::Id>>(focused_actions))
        .is_some_and(|ids| {
            ui.memory(|memory| memory.focused().is_some_and(|id| ids.contains(&id)))
        });
    if ui.rect_contains_pointer(row)
        || image_response.has_focus()
        || toolbar_has_focus
        || egui::Popup::is_id_open(ui.ctx(), focused_actions.with("menu"))
    {
        render_actions(
            ui,
            row,
            rect,
            view,
            &block.id,
            editable,
            caption_id,
            focused_actions,
            palette,
            commands,
        );
    }
    let editing_caption = ui.data(|data| data.get_temp::<bool>(caption_id).unwrap_or(false));
    if editable && (editing_caption || !block.text.is_empty()) {
        let input = ui.add(
            egui::TextEdit::multiline(&mut block.text)
                .id(caption_id.with("input"))
                .frame(egui::Frame::NONE)
                .desired_rows(1)
                .desired_width(content_width)
                .font(egui::FontId::proportional(FONT_CAPTION))
                .hint_text(i18n::t("image_add_caption")),
        );
        if input.changed() {
            block.rich_text = vec![crate::model::RichText::text(block.text.clone())];
        }
        if editing_caption && input.lost_focus() {
            ui.data_mut(|data| data.remove::<bool>(caption_id));
        }
    } else if !block.text.is_empty() {
        ui.label(egui::RichText::new(&block.text).size(FONT_CAPTION));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_actions(
    ui: &mut egui::Ui,
    row: Rect,
    rect: Rect,
    view: &ContentView,
    block: &str,
    editable: bool,
    caption_id: egui::Id,
    focused_actions: egui::Id,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let page = view.current_page.as_str();
    let actions_width = SPACE_24 * 5.0 + SPACE_4 * 6.0;
    let right = rect
        .right()
        .max(row.left() + row.width().min(actions_width));
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .id_salt((block, "image_actions"))
            .max_rect(Rect::from_min_max(
                row.left_top(),
                egui::pos2(right, row.bottom()),
            ))
            .layout(egui::Layout::top_down(egui::Align::Max)),
    );
    let mut ids = Vec::new();
    popover_frame_compact(palette).show(&mut overlay, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_4;
            let mut icon = |ui: &mut egui::Ui, glyph, key| {
                let button =
                    labeled_icon_button(ui, SPACE_24, &i18n::t(key), palette, |p, r, c| {
                        draw_material_icon(p, r, glyph, c)
                    });
                ids.push(button.id);
                button
            };
            let open = |crop| Command::OpenImageViewer {
                page: page.into(),
                block: block.into(),
                crop,
            };
            if editable {
                if icon(ui, ICON_CHAT_BUBBLE, "comment").clicked() {
                    commands.push(Command::OpenBlockComments(block.into()));
                }
                if icon(ui, ICON_SUBTITLES, "image_add_caption").clicked() {
                    ui.data_mut(|data| data.insert_temp(caption_id, true));
                    ui.memory_mut(|memory| memory.request_focus(caption_id.with("input")));
                }
                if icon(ui, ICON_CROP, "image_crop").clicked() {
                    commands.push(open(true));
                }
            }
            if icon(ui, ICON_OPEN_IN_FULL, "image_expand").clicked() {
                commands.push(open(false));
            }
            let more = icon(ui, ICON_MORE_HORIZ, "image_more_actions");
            let search_id = focused_actions.with("search");
            if more.clicked() {
                ui.data_mut(|data| data.remove_temp::<String>(search_id));
            }
            menu_popup(&more, palette)
                .id(focused_actions.with("menu"))
                .show(|ui| {
                    ui.set_width(crate::ui::constants::POPOVER_SIDEBAR_WIDTH);
                    let previous = ui.data(|data| data.get_temp::<String>(search_id));
                    let focus = previous.is_none();
                    let mut query = previous.unwrap_or_default();
                    let width = ui.available_width();
                    let search = input_field(
                        ui,
                        &mut query,
                        &i18n::ui_text("Search actions"),
                        width,
                        false,
                        100,
                        palette,
                    );
                    if focus {
                        search.request_focus();
                    }
                    ui.data_mut(|data| data.insert_temp(search_id, query.clone()));
                    ui.add_space(SPACE_6);
                    let needle = query.trim().to_lowercase();
                    let matches = |label: &str| label.to_lowercase().contains(&needle);
                    let image_command = |destination| Command::RelocateImage {
                        page: page.into(),
                        block: block.into(),
                        destination,
                    };
                    let mut found = false;
                    for (key, edit, action) in [
                        ("image_expand", false, open(false)),
                        (
                            "image_download",
                            false,
                            Command::DownloadImageBlock {
                                page: page.into(),
                                block: block.into(),
                            },
                        ),
                        ("image_crop", true, open(true)),
                        (
                            "image_reset_width",
                            true,
                            Command::ResizeImageBlock {
                                page: page.into(),
                                block: block.into(),
                                width_percent: 100,
                            },
                        ),
                        (
                            "image_reset_crop",
                            true,
                            Command::SetImageCrop {
                                page: page.into(),
                                block: block.into(),
                                crop: None,
                            },
                        ),
                        ("comment", true, Command::OpenBlockComments(block.into())),
                        ("delete", true, image_command(None)),
                    ] {
                        let label = i18n::t(key);
                        if (!edit || editable) && matches(&label) {
                            found = true;
                            if menu_button(ui, &label, "", palette).clicked() {
                                commands.push(action);
                                ui.close();
                            }
                        }
                    }
                    if editable && matches(&i18n::t("image_add_caption")) {
                        found = true;
                        if menu_button(ui, &i18n::t("image_add_caption"), "", palette).clicked() {
                            ui.data_mut(|data| data.insert_temp(caption_id, true));
                            ui.memory_mut(|memory| memory.request_focus(caption_id.with("input")));
                            ui.close();
                        }
                    }
                    let move_to = i18n::t("move_to");
                    if editable
                        && matches(&move_to)
                        && view.image_move_pages.iter().any(|(id, _)| id != page)
                    {
                        found = true;
                        let trigger = menu_button(ui, &move_to, "›", palette);
                        egui::containers::menu::SubMenu::new().show(ui, &trigger, |ui| {
                            ui.set_width(crate::ui::constants::POPOVER_SIDEBAR_WIDTH);
                            crate::ui::autoscroll::ScrollArea::vertical()
                                .max_height(250.0)
                                .show(ui, |ui| {
                                    for (id, title) in
                                        view.image_move_pages.iter().filter(|(id, _)| id != page)
                                    {
                                        if menu_button(ui, title, "", palette).clicked() {
                                            commands.push(image_command(Some(id.clone())));
                                            ui.close_kind(egui::UiKind::Menu);
                                        }
                                    }
                                });
                        });
                    }
                    if !found {
                        ui.label(i18n::ui_text("No matching actions"));
                    }
                });
        });
    });
    ui.data_mut(|data| data.insert_temp(focused_actions, ids));
}
