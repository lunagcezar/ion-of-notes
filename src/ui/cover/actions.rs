use std::sync::{Arc, Mutex};

use crate::model::{CoverDesign, ImageAsset, ImageAssetKind, Page};
use crate::ui::{app::NotionApp, image_asset};
use base64::Engine as _;
use image_asset::{MAX_DIMENSION, ValidatedImage};

use super::{CoverAction, CoverSource};

type ResultSlot = Arc<Mutex<Option<Result<ImageAsset, String>>>>;

#[derive(Clone)]
struct CoverJob {
    snapshot: (Option<String>, Option<CoverDesign>),
    workspace_id: String,
    session: String,
    page_id: String,
    result: ResultSlot,
}

#[derive(Clone)]
enum ImportState {
    Loading(CoverJob),
    Failed {
        workspace_id: String,
        session: String,
        page_id: String,
        message: String,
    },
}

fn key() -> egui::Id {
    egui::Id::unique("page_cover_import")
}

pub(super) fn load_status(
    ctx: &egui::Context,
    workspace_id: &str,
    page_id: &str,
) -> Option<String> {
    match ctx.data(|data| data.get_temp::<ImportState>(key())) {
        Some(ImportState::Loading(job))
            if job.workspace_id == workspace_id && job.page_id == page_id =>
        {
            Some("Loading cover image…".to_string())
        }
        Some(ImportState::Failed {
            workspace_id: workspace,
            page_id: page,
            message,
            ..
        }) if workspace == workspace_id && page == page_id => Some(message),
        _ => None,
    }
}

impl NotionApp {
    pub(in crate::ui) fn apply_cover(&mut self, action: CoverAction, ctx: &egui::Context) {
        match action {
            CoverAction::Load(page_id, source) => self.start_cover_load(page_id, source, ctx),
            CoverAction::Change(page_id, cover) => {
                if let Some(page) = self
                    .workspace
                    .page_mut(&page_id)
                    .filter(|page| !page.locked)
                {
                    assign_cover(page, cover);
                    // Explicit adjustments supersede a previously requested upload.
                    ctx.data_mut(|data| {
                        let applies = match data.get_temp::<ImportState>(key()) {
                            Some(ImportState::Loading(job)) => job.page_id == page_id,
                            Some(ImportState::Failed { page_id: id, .. }) => id == page_id,
                            None => false,
                        };
                        if applies {
                            data.remove::<ImportState>(key());
                        }
                    });
                    self.pending_edits.mark(ctx.input(|input| input.time));
                }
            }
            CoverAction::Focus(page_id, focus) => {
                if let Some(page) = self
                    .workspace
                    .page_mut(&page_id)
                    .filter(|page| !page.locked)
                {
                    page.cover_focus = focus.min(1000);
                    self.pending_edits.mark(ctx.input(|input| input.time));
                }
            }
            CoverAction::Download(page_id) => {
                if let Some(page) = self.workspace.page(&page_id)
                    && let Err(error) = download(ctx, page)
                {
                    self.page_status = Some(error);
                }
            }
        }
    }

    fn start_cover_load(&mut self, page_id: String, source: CoverSource, ctx: &egui::Context) {
        let Some(page) = self.workspace.page(&page_id).filter(|page| !page.locked) else {
            return;
        };
        let workspace_id = self.workspace.settings.id.clone();
        let session = self.collaboration.session.clone();
        let file = if matches!(&source, CoverSource::File) {
            let Some(path) = image_asset::pick_file() else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let result = ResultSlot::default();
        let worker_result = Arc::clone(&result);
        let snapshot = (page.cover.clone(), page.cover_design.clone());
        ctx.data_mut(|data| {
            data.insert_temp(
                key(),
                ImportState::Loading(CoverJob {
                    snapshot,
                    workspace_id,
                    session,
                    page_id,
                    result,
                }),
            )
        });
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let loaded = match source {
                CoverSource::File => file
                    .ok_or_else(|| "Choose an image file.".to_string())
                    .and_then(|path| image_asset::read_file(&path, MAX_DIMENSION)),
                CoverSource::Clipboard => {
                    image_asset::clipboard_image(MAX_DIMENSION).and_then(|image| {
                        image.ok_or_else(|| "There is no image on the clipboard.".to_string())
                    })
                }
                CoverSource::Link(url) => image_asset::fetch_url(&url, MAX_DIMENSION),
            }
            .and_then(compact_asset);
            if let Ok(mut result) = worker_result.lock() {
                *result = Some(loaded);
            }
            repaint.request_repaint();
        });
    }

    pub(in crate::ui) fn poll_cover(&mut self, ctx: &egui::Context) {
        let state = ctx.data(|data| data.get_temp::<ImportState>(key()));
        let session = &self.collaboration.session;
        let job = match state {
            Some(ImportState::Loading(job)) if &job.session == session => job,
            Some(ImportState::Failed { session: owner, .. }) if &owner == session => return,
            Some(_) => {
                ctx.data_mut(|data| data.remove::<ImportState>(key()));
                return;
            }
            None => return,
        };
        let Some(result) = job.result.lock().ok().and_then(|mut result| result.take()) else {
            return;
        };
        ctx.data_mut(|data| data.remove::<ImportState>(key()));
        if let Some(page) = self.workspace.page_mut(&job.page_id)
            && !page.locked
            && page.cover == job.snapshot.0
            && page.cover_design == job.snapshot.1
        {
            match result {
                Ok(asset) => {
                    assign_cover(page, Some(CoverDesign::Image(Box::new(asset))));
                    self.pending_edits.mark(ctx.input(|input| input.time));
                }
                Err(message) => ctx.data_mut(|data| {
                    data.insert_temp(
                        key(),
                        ImportState::Failed {
                            workspace_id: job.workspace_id,
                            session: job.session,
                            page_id: job.page_id,
                            message,
                        },
                    );
                }),
            }
        }
    }
}

fn assign_cover(page: &mut Page, design: Option<CoverDesign>) {
    page.cover = None;
    page.cover_design = design;
    page.cover_focus = 500;
}

fn compact_asset(mut image: ValidatedImage) -> Result<ImageAsset, String> {
    // Keep the base64 page attachment below the transport request budget.
    const MAX_STORED_PNG: usize = 720 * 1024;
    if image.png.len() > MAX_STORED_PNG {
        let mut bitmap = ::image::load_from_memory(&image.png)
            .map_err(|error| error.to_string())?
            .to_rgba8();
        while image.png.len() > MAX_STORED_PNG {
            bitmap = ::image::imageops::resize(
                &bitmap,
                (bitmap.width() * 3 / 4).max(1),
                (bitmap.height() * 3 / 4).max(1),
                ::image::imageops::FilterType::Triangle,
            );
            image.png = image_asset::encode_png(&bitmap)?;
        }
        image.width = bitmap.width();
        image.height = bitmap.height();
    }
    Ok(image_asset::asset_from_image(
        "Page cover",
        ImageAssetKind::PageCover,
        image,
    ))
}

fn download(ctx: &egui::Context, page: &Page) -> Result<(), String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("PNG image", &["png"])
        .set_file_name("page-cover.png")
        .save_file()
    else {
        return Ok(());
    };
    let bytes = if let Some(CoverDesign::Gradient(gradient)) = page.cover_design {
        let sample = super::picker::gradient_sampler(gradient);
        let bitmap = ::image::RgbaImage::from_fn(1440, 360, |x, y| {
            let [r, g, b] = sample(x as f32 / 1439.0, y as f32 / 359.0);
            ::image::Rgba([r, g, b, 255])
        });
        image_asset::encode_png(&bitmap)?
    } else if let Some(asset) = super::image(ctx, page) {
        base64::engine::general_purpose::STANDARD
            .decode(asset.data.as_bytes())
            .map_err(|error| error.to_string())?
    } else {
        return Err("There is no cover to download.".to_string());
    };
    std::fs::write(path, bytes).map_err(|error| error.to_string())
}
