//! Image block geometry and centered resize handles.

use egui::{Color32, Pos2, Rect, Sense, Vec2};

use crate::{
    i18n,
    model::{Block, ImageBlock},
    ui::{commands::Command, constants::SPACE_6, image_asset, palette::Palette},
};

pub(super) fn render(
    ui: &mut egui::Ui,
    block: &Block,
    page: &str,
    content_width: f32,
    editable: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(ImageBlock {
        asset,
        width_percent,
    }) = &block.image
    else {
        ui.label(i18n::t("image_drop_unreadable"));
        return;
    };
    let preview_id = ui.make_persistent_id(("image_resize", &block.id));
    let preview = ui.data(|data| data.get_temp::<u8>(preview_id));
    let scale = f32::from(preview.unwrap_or(*width_percent).clamp(10, 100)) / 100.0;
    let width = content_width * scale;
    let aspect = asset.width.max(1) as f32 / asset.height.max(1) as f32;
    let (row, _) = ui.allocate_exact_size(Vec2::new(content_width, width / aspect), Sense::hover());
    let rect = Rect::from_center_size(row.center(), Vec2::new(width, row.height()));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if !image_asset::paint(&painter, rect, asset) {
        painter.rect_filled(rect, 0, palette.hover);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            i18n::t("image_drop_unreadable"),
            egui::FontId::proportional(crate::ui::constants::FONT_ROW),
            palette.muted,
        );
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
    if !block.text.is_empty() {
        ui.label(&block.text);
    }
}
