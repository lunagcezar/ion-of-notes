//! Expanded image preview and nondestructive crop selection.

use base64::Engine as _;
use egui::{Color32, Pos2, Rect, Sense, Vec2};

use crate::{
    i18n::t,
    model::{ImageAsset, ImageBlock, ImageCrop},
    ui::{
        app::IonOfNotesApp,
        commands::Command,
        constants::{SPACE_8, SPACE_16, TITLE_BAR_HEIGHT},
        image_asset,
        palette::Palette,
        widgets::{ButtonStyle, action_button},
    },
};

pub(super) struct ImageViewer {
    page: String,
    block: String,
    cropping: bool,
    draft: Option<ImageCrop>,
    origin: Option<Pos2>,
    zoom: f32,
    pan: Vec2,
}

pub(super) fn image_uv(crop: Option<ImageCrop>) -> Rect {
    let [l, t, r, b] = crop.map_or([0, 0, 1000, 1000], ImageCrop::edges);
    Rect::from_min_max(
        egui::pos2(f32::from(l) / 1000.0, f32::from(t) / 1000.0),
        egui::pos2(f32::from(r) / 1000.0, f32::from(b) / 1000.0),
    )
}

impl IonOfNotesApp {
    fn find_image(&self, page: &str, block: &str) -> Option<&ImageBlock> {
        self.workspace
            .page(page)?
            .blocks
            .iter()
            .find(|item| item.id == block)?
            .image
            .as_ref()
    }

    pub(in crate::ui) fn open_image_viewer(&mut self, page: String, block: String, cropping: bool) {
        if let Some(image) = self.find_image(&page, &block) {
            self.image_viewer = Some(ImageViewer {
                page,
                block,
                cropping,
                draft: image.crop,
                origin: None,
                zoom: 1.0,
                pan: Vec2::ZERO,
            });
        }
    }

    pub(in crate::ui) fn download_image_block(&mut self, page: &str, block: &str) {
        if let Some(image) = self.find_image(page, block)
            && let Err(error) = download(&image.asset)
        {
            self.page_status = Some(error);
        }
    }

    pub(super) fn render_image_viewer(
        &mut self,
        ctx: &egui::Context,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) {
        let Some(viewer) = self.image_viewer.as_ref() else {
            return;
        };
        let Some(image) = self.find_image(&viewer.page, &viewer.block).cloned() else {
            self.image_viewer = None;
            return;
        };
        if let Some(viewer) = self.image_viewer.as_mut() {
            viewer.render(ctx, &image, palette, commands);
        }
    }
}

impl ImageViewer {
    fn render(
        &mut self,
        ctx: &egui::Context,
        image: &ImageBlock,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) {
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            commands.push(Command::CloseImageViewer);
            return;
        }
        let screen = ctx.content_rect();
        let panel = Rect::from_min_max(screen.min + egui::vec2(0.0, TITLE_BAR_HEIGHT), screen.max);
        egui::Area::new(egui::Id::unique("image_viewer"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.min)
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_min_size(panel.size());
                ui.set_clip_rect(panel);
                ui.painter()
                    .rect_filled(panel, 0, Color32::from_black_alpha(235));
                let mut content =
                    ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink(SPACE_16)));
                let controls = content
                    .horizontal(|ui| self.controls(ui, palette, commands))
                    .response
                    .rect;
                let canvas = Rect::from_min_max(
                    egui::pos2(panel.left() + SPACE_16, controls.bottom() + SPACE_8),
                    panel.max - egui::vec2(SPACE_16, SPACE_16),
                );
                self.paint_canvas(ui, canvas, image);
            });
    }

    fn controls(&mut self, ui: &mut egui::Ui, palette: &Palette, commands: &mut Vec<Command>) {
        let button = |ui: &mut egui::Ui, key| {
            action_button(ui, &t(key), ButtonStyle::Small, None, palette).clicked()
        };
        if self.cropping {
            if button(ui, "image_apply_crop") {
                commands.push(Command::SetImageCrop {
                    page: self.page.clone(),
                    block: self.block.clone(),
                    crop: self.draft,
                });
            }
            if button(ui, "image_reset_crop") {
                self.draft = None;
            }
            ui.label(t("image_select_crop_region"));
        } else {
            if button(ui, "image_zoom_out") {
                self.zoom = (self.zoom / 1.25).max(1.0);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.0));
            if button(ui, "image_zoom_in") {
                self.zoom = (self.zoom * 1.25).min(8.0);
            }
            if button(ui, "image_fit") {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            if button(ui, "image_download") {
                commands.push(Command::DownloadImageBlock {
                    page: self.page.clone(),
                    block: self.block.clone(),
                });
            }
        }
        if button(ui, "image_close") {
            commands.push(Command::CloseImageViewer);
        }
    }

    fn paint_canvas(&mut self, ui: &mut egui::Ui, canvas: Rect, image: &ImageBlock) {
        let Ok(texture) = image_asset::texture(ui.ctx(), &image.asset) else {
            return;
        };
        let uv = image_uv(if self.cropping { None } else { image.crop });
        let size = texture.size_vec2() * uv.size();
        let scale = (canvas.width() / size.x).min(canvas.height() / size.y);
        let response = ui.interact(canvas, ui.make_persistent_id("image_canvas"), Sense::drag());
        if !self.cropping {
            if response.hovered() {
                let scroll = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
                self.zoom = (self.zoom * (scroll * 0.003).exp()).clamp(1.0, 8.0);
            }
            self.pan += response.drag_delta();
        }
        let image_size = size * scale * self.zoom;
        let max_pan = ((image_size - canvas.size()) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-max_pan, max_pan);
        let rect = Rect::from_center_size(canvas.center() + self.pan, image_size);
        let painter = ui.painter().with_clip_rect(canvas);
        painter.image(texture.id(), rect, uv, Color32::WHITE);
        if self.cropping {
            if response.drag_started() {
                self.origin = ui
                    .input(|input| input.pointer.press_origin())
                    .filter(|pos| rect.contains(*pos));
            }
            if let Some(origin) = self.origin
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let a = (origin - rect.min) / rect.size() * 1000.0;
                let b = (rect.clamp(pointer) - rect.min) / rect.size() * 1000.0;
                self.draft = Some(ImageCrop::from_edges(
                    a.x as u16, a.y as u16, b.x as u16, b.y as u16,
                ));
            }
            if response.drag_stopped() {
                self.origin = None;
            }
            if let Some(crop) = self.draft {
                let bounds = image_uv(Some(crop));
                let selection = Rect::from_min_max(
                    rect.min + bounds.min.to_vec2() * rect.size(),
                    rect.min + bounds.max.to_vec2() * rect.size(),
                );
                painter.rect_stroke(
                    selection,
                    0,
                    egui::Stroke::new(2.0, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}

fn download(asset: &ImageAsset) -> Result<(), String> {
    let extension = image_asset::extension_for_mime(&asset.mime);
    let filter = match extension {
        "png" => ("PNG image", vec!["png"]),
        "svg" => ("SVG image", vec!["svg"]),
        _ => ("WebP image", vec!["webp"]),
    };
    if let Some(path) = rfd::FileDialog::new()
        .add_filter(filter.0, &filter.1)
        .set_file_name(&asset.name)
        .save_file()
    {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&asset.data)
            .map_err(|error| error.to_string())?;
        std::fs::write(path, bytes).map_err(|error| error.to_string())?;
    }
    Ok(())
}
