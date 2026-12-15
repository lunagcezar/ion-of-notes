//! Page cover rendering and geometry. The crop draft lives in the UI until saved.

mod actions;
mod picker;

use std::borrow::Cow;

use crate::model::{CoverDesign, CoverGradient, ImageAsset, Page};
use egui::{Align2, Color32, Pos2, Rect, Sense, Vec2};

use super::{commands::Command, constants::PAGE_COVER_HEIGHT, image_asset, palette::Palette};

#[derive(Debug, Clone)]
pub(super) enum CoverSource {
    File,
    Clipboard,
    Link(String),
}

#[derive(Debug, Clone)]
pub(super) enum CoverAction {
    Load(String, CoverSource),
    Change(String, Option<CoverDesign>),
    Focus(String, u16),
    Download(String),
}

const GALLERY: [(&str, CoverGradient); 8] = [
    ("Twilight", gradient([39, 26, 65], [101, 97, 174], 35)),
    ("Saltwater", gradient([8, 69, 88], [105, 205, 192], 150)),
    ("Dune", gradient([96, 54, 43], [245, 187, 125], 25)),
    ("Cloudbank", gradient([81, 104, 143], [231, 230, 221], 68)),
    ("Copper", gradient([85, 24, 34], [208, 105, 68], 325)),
    ("Canopy", gradient([19, 48, 45], [132, 166, 105], 25)),
    ("Thistle", gradient([93, 53, 100], [226, 152, 146], 80)),
    ("Slate", gradient([44, 54, 65], [113, 132, 145], 20)),
];

const fn gradient(start: [u8; 3], end: [u8; 3], angle: u16) -> CoverGradient {
    CoverGradient { start, end, angle }
}

pub(super) fn add_default(page: &Page, commands: &mut Vec<Command>) {
    commands.push(Command::PageCover(CoverAction::Change(
        page.id.clone(),
        Some(CoverDesign::Gradient(GALLERY[0].1)),
    )));
}

/// The normalized rectangle for an aspect-preserving, full-bleed image.
/// Only the vertical crop uses the stored focus; horizontal overflow is centered.
pub fn cover_crop(image: [u32; 2], viewport: Vec2, focus: f32) -> Rect {
    let (visible, _) = cover_geometry(image, viewport);
    let left = (1.0 - visible.x) / 2.0;
    let top = (1.0 - visible.y) * focus.clamp(0.0, 1.0);
    Rect::from_min_size(Pos2::new(left, top), visible)
}

fn cover_geometry(image: [u32; 2], viewport: Vec2) -> (Vec2, f32) {
    let size = egui::vec2(image[0].max(1) as f32, image[1].max(1) as f32);
    let viewport = viewport.max(Vec2::splat(1.0));
    let scale = (viewport.x / size.x).max(viewport.y / size.y);
    let scaled = size * scale;
    (
        (viewport / scaled).min(Vec2::splat(1.0)),
        (scaled.y - viewport.y).max(0.0),
    )
}

pub fn drag_cover_focus(focus: f32, drag_y: f32, overflow_y: f32) -> f32 {
    if overflow_y > 0.5 {
        (focus - drag_y / overflow_y).clamp(0.0, 1.0)
    } else {
        focus
    }
}

pub(super) fn image<'a>(ctx: &egui::Context, page: &'a Page) -> Option<Cow<'a, ImageAsset>> {
    match &page.cover_design {
        Some(CoverDesign::Image(asset)) => Some(Cow::Borrowed(asset)),
        Some(CoverDesign::Gradient(_)) => None,
        None => page
            .cover
            .as_deref()
            .and_then(|cover| image_asset::resolve(ctx, cover))
            .map(Cow::Owned),
    }
}

pub(super) fn render_cover(
    ui: &mut egui::Ui,
    page: &Page,
    workspace_id: &str,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    let asset = image(ui.ctx(), page);
    let gradient = match page.cover_design {
        Some(CoverDesign::Gradient(design)) => Some(design),
        _ => None,
    };
    if asset.is_none() && gradient.is_none() && page.cover.is_none() {
        return None;
    }
    let width = ui.available_width();
    let height = (width * 0.26).clamp(120.0, PAGE_COVER_HEIGHT);
    let viewport = egui::vec2(width, height);
    let overflow = asset.as_ref().map_or(0.0, |asset| {
        cover_geometry([asset.width, asset.height], viewport).1
    });
    let key = ui.scope_id().with(("cover_draft", workspace_id, &page.id));
    let saved = f32::from(page.cover_focus.min(1000)) / 1000.0;
    let mut draft = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(key))
        .filter(|_| !page.locked && overflow > 0.5);
    let editing = draft.is_some();
    let (rect, response) = ui.allocate_exact_size(
        viewport,
        if editing {
            Sense::drag()
        } else {
            Sense::hover()
        },
    );
    if let Some(focus) = &mut draft {
        if response.dragged() {
            *focus = drag_cover_focus(*focus, response.drag_delta().y, overflow);
        }
        ui.ctx().set_cursor_icon(if response.dragged() {
            egui::CursorIcon::Grabbing
        } else if response.hovered() {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::Default
        });
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, palette.hover);
    if let Some(gradient) = gradient {
        picker::paint_gradient(&painter, rect, gradient);
    } else if let Some(asset) = &asset
        && let Ok(texture) = image_asset::texture(ui.ctx(), asset)
    {
        painter.image(
            texture.id(),
            rect,
            cover_crop(
                [asset.width, asset.height],
                viewport,
                draft.unwrap_or(saved),
            ),
            Color32::WHITE,
        );
    }
    if editing {
        let label = "Drag vertically to reposition the cover";
        let caption = painter.layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
        let backdrop =
            Rect::from_center_size(rect.center(), caption.size() + egui::vec2(24.0, 14.0));
        painter.rect_filled(backdrop, 6.0, Color32::from_black_alpha(170));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
    let toolbar = Rect::from_min_max(rect.min + Vec2::splat(10.0), rect.max - Vec2::splat(10.0));
    let mut controls = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("cover_actions", &page.id))
            .max_rect(toolbar)
            .layout(egui::Layout::right_to_left(egui::Align::Min)),
    );
    controls.set_clip_rect(controls.clip_rect().intersect(rect));
    super::widgets::popover_frame_compact(palette).show(&mut controls, |ui| {
        ui.horizontal(|ui| {
            if editing {
                if super::widgets::tab_button(ui, "Save position", true, None, palette).clicked()
                    && let Some(focus) = draft.take()
                {
                    commands.push(Command::PageCover(CoverAction::Focus(
                        page.id.clone(),
                        (focus * 1000.0).round() as u16,
                    )));
                }
                if super::widgets::tab_button(ui, "Cancel", false, None, palette).clicked()
                    || ui.input(|input| input.key_pressed(egui::Key::Escape))
                {
                    draft = None;
                }
            } else {
                if !page.locked {
                    let anchor =
                        super::widgets::tab_button(ui, "Change cover", false, None, palette);
                    picker::picker(&anchor, page, workspace_id, palette, commands);
                }
                if !page.locked
                    && ui
                        .add_enabled_ui(overflow > 0.5, |ui| {
                            super::widgets::tab_button(ui, "Reposition", false, None, palette)
                        })
                        .inner
                        .on_disabled_hover_text("This cover already fits vertically")
                        .clicked()
                {
                    draft = Some(saved);
                }
                if super::widgets::tab_button(
                    ui,
                    "Download",
                    false,
                    Some(egui_material_icons::icons::ICON_DOWNLOAD),
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::PageCover(CoverAction::Download(page.id.clone())));
                }
            }
        });
    });
    ui.ctx().data_mut(|data| {
        if let Some(draft) = draft {
            data.insert_temp(key, draft);
        } else {
            data.remove_temp::<f32>(key);
        }
    });
    Some(rect)
}
