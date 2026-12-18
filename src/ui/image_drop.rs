//! Decode dropped images off the UI thread and bind results to their page.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

use crate::model::{ImageAssetKind, ImageBlock};
use crate::ui::{app::NotionApp, commands::Command, image_asset};

#[derive(Clone, Debug)]
pub(super) struct ImageDropTarget {
    pub page: String,
    pub before: Option<String>,
}

type ImageResults = Vec<Result<ImageBlock, String>>;

pub(super) struct ImageDropJob {
    session: String,
    target: ImageDropTarget,
    result: Receiver<ImageResults>,
}

impl NotionApp {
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
            for item in result {
                match item {
                    Ok(image) => images.push(image),
                    Err(error) => self.page_status = Some(error),
                }
            }
            if !images.is_empty() {
                commands.push(Command::InsertImageBlocks(target, images));
            }
        }
    }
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

fn load_image(path: PathBuf) -> Result<ImageBlock, String> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let image = image_asset::read_file(&path, image_asset::MAX_DIMENSION)?;
    let image = image_asset::compact(image, 256 * 1024)?;
    Ok(ImageBlock::new(image_asset::asset_from_image(
        name,
        ImageAssetKind::BlockImage,
        image,
    )))
}
