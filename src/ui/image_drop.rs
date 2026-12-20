//! Decode dropped images off the UI thread and bind results to their page.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

use crate::model::{ImageAssetKind, ImageBlock};
use crate::ui::{app::IonOfNotesApp, commands::Command, image_asset};

#[derive(Clone, Debug)]
pub(super) struct ImageDropTarget {
    pub page: String,
    pub before: Option<String>,
}

type ImageResults = Vec<Result<image_asset::ValidatedImage, String>>;

pub(super) struct ImageDropJob {
    session: String,
    pub(super) target: ImageDropTarget,
    result: Receiver<ImageResults>,
}

impl IonOfNotesApp {
    pub(in crate::ui) fn load_dropped_images(
        &mut self,
        target: ImageDropTarget,
        files: Vec<PathBuf>,
        ctx: &egui::Context,
    ) {
        if !self
            .workspace
            .page(&target.page)
            .is_some_and(|page| !page.locked && !page.trashed)
        {
            return;
        }
        let (sender, result) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(files.into_iter().map(load_image).collect());
            repaint.request_repaint();
        });
        self.pending_image_drops.push_back(ImageDropJob {
            session: self.collaboration.session.clone(),
            target,
            result,
        });
    }

    pub(super) fn poll_image_drops(&mut self, commands: &mut Vec<Command>) {
        while let Some(job) = self.pending_image_drops.front() {
            if job.session != self.collaboration.session {
                self.pending_image_drops.pop_front();
                continue;
            }
            let result = match job.result.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pending_image_drops.pop_front();
                    continue;
                }
            };
            let target = job.target.clone();
            self.pending_image_drops.pop_front();
            let mut images = Vec::new();
            let mut names = Vec::new();
            for item in result {
                match item {
                    Ok(image) => {
                        let name = image_asset::next_media_name(
                            &self.workspace,
                            Some(&target.page),
                            image.mime,
                            &names,
                        );
                        names.push(name.clone());
                        images.push(ImageBlock::new(
                            image_asset::asset_from_image(name, ImageAssetKind::BlockImage, image)
                                .with_page_id(Some(&target.page)),
                        ));
                    }
                    Err(error) => self.page_status = Some(error),
                }
            }
            if !images.is_empty() {
                commands.push(Command::InsertImageBlocks(target, images));
            }
        }
    }
}

const SAMPLE_KEY: &str = "native_image_drag_pointer";

pub(super) fn sample_pointer(ctx: &egui::Context, frame: &eframe::Frame) {
    let id = egui::Id::unique(SAMPLE_KEY);
    let position = (hovering_image(ctx)
        || ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .any(|file| is_image_drop(file.path()))
        }))
    .then(|| native_pointer(ctx, frame))
    .flatten();
    ctx.data_mut(|data| {
        data.remove_temp::<egui::Pos2>(id);
        if let Some(position) = position {
            data.insert_temp(id, position);
        }
    });
    if hovering_image(ctx) {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

pub(super) fn pointer(ctx: &egui::Context) -> Option<egui::Pos2> {
    ctx.data(|data| data.get_temp(egui::Id::unique(SAMPLE_KEY)))
        .or_else(|| ctx.pointer_hover_pos())
}

pub(super) fn hovering_image(ctx: &egui::Context) -> bool {
    ctx.input(|input| {
        input.raw.hovered_files.iter().any(|file| {
            file.path.as_deref().is_some_and(is_image_drop) || file.mime.starts_with("image/")
        })
    })
}

#[cfg(windows)]
fn native_pointer(ctx: &egui::Context, frame: &eframe::Frame) -> Option<egui::Pos2> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos,
    };

    let RawWindowHandle::Win32(window) = frame.window_handle().ok()?.as_raw() else {
        return None;
    };
    let mut point = POINT::default();
    // The frame owns a live HWND and the OS writes both results into `point`.
    if unsafe {
        GetCursorPos(&mut point) == 0 || ScreenToClient(window.hwnd.get() as _, &mut point) == 0
    } {
        return None;
    }
    let scale = ctx.pixels_per_point();
    Some(egui::pos2(point.x as f32 / scale, point.y as f32 / scale))
}

#[cfg(not(windows))]
fn native_pointer(_: &egui::Context, _: &eframe::Frame) -> Option<egui::Pos2> {
    None
}

pub(in crate::ui) fn take_dropped_images(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input_mut(|input| {
        let (images, other): (Vec<_>, Vec<_>) = std::mem::take(&mut input.raw.dropped_files)
            .into_iter()
            .partition(|file| is_image_drop(file.path()));
        input.raw.dropped_files = other;
        images.into_iter().map(|file| file.path().into()).collect()
    })
}

fn is_image_drop(path: &Path) -> bool {
    path.to_str().is_some_and(image_asset::extension_allowed)
}

fn load_image(path: PathBuf) -> Result<image_asset::ValidatedImage, String> {
    let image = image_asset::read_file(&path, image_asset::MAX_DIMENSION)?;
    image_asset::compact(image, 256 * 1024)
}
