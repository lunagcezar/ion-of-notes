//! Desktop video viewer: lists validated page videos and opens one with the
//! operating system media handler (spec-352, ADR-021).

use egui::{Align2, CornerRadius, Margin, Vec2};

use crate::{
    i18n,
    model::{FileUpload, UploadStatus},
    ui::{
        app::IonOfNotesApp,
        commands::Command,
        constants as metrics,
        palette::{Palette, strong_font},
        widgets::{popover_frame_compact, primary_button_auto},
    },
};

const MAX_VIDEO_BYTES: usize = 50 * 1024 * 1024;

pub(super) struct VideoViewer {
    pub(super) page: String,
    pub(super) status: Option<String>,
}

impl IonOfNotesApp {
    pub(in crate::ui) fn open_video_viewer(&mut self) {
        self.video_viewer = Some(VideoViewer {
            page: self.current_page.clone(),
            status: None,
        });
    }

    fn set_video_status(&mut self, message: String) {
        if let Some(viewer) = self.video_viewer.as_mut() {
            viewer.status = Some(message);
        } else {
            self.page_status = Some(message);
        }
    }

    /// Pick one MP4/WebM file, upload it through the shared media endpoint
    /// and refresh the viewer (spec-352).
    pub(in crate::ui) fn upload_page_video(&mut self) {
        let Some(path) = super::platform::pick_file(&[("Video", &["mp4", "webm"])]) else {
            return;
        };
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.set_video_status(format!("Could not read the video: {error}"));
                return;
            }
        };
        if metadata.len() > MAX_VIDEO_BYTES as u64 {
            self.set_video_status(i18n::t("video_too_large"));
            return;
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.set_video_status(format!("Could not read the video: {error}"));
                return;
            }
        };
        let page_id = self.current_page.clone();
        match self
            .session
            .client_mut()
            .upload_video_v2(&bytes, Some(&page_id))
        {
            Ok(video) => {
                let now = crate::model::now_iso();
                self.workspace.file_uploads.push(FileUpload {
                    object: "file_upload".to_string(),
                    id: video.id.clone(),
                    created_time: now.clone(),
                    last_edited_time: now,
                    expiry_time: None,
                    status: UploadStatus::Uploaded,
                    filename: Some(video.name.clone()),
                    content_type: Some(video.mime.clone()),
                    content_length: Some(video.size as u64),
                    upload_url: None,
                    complete_url: None,
                    created_by: None,
                    page_id: Some(page_id.clone()),
                });
                let message = i18n::t_arg("video_uploaded", "name", &video.name);
                if let Some(viewer) = self.video_viewer.as_mut() {
                    viewer.status = Some(message);
                } else {
                    self.video_viewer = Some(VideoViewer {
                        page: page_id,
                        status: Some(message),
                    });
                }
            }
            Err(error) => self.set_video_status(error.to_string()),
        }
    }

    /// Fetch one validated video blob and hand the staged file to the OS
    /// media handler. Only workspace-recorded video ids are accepted.
    pub(in crate::ui) fn play_page_video(&mut self, id: &str) {
        let Some(upload) = self
            .workspace
            .file_uploads
            .iter()
            .find(|upload| upload.id == id)
            .cloned()
        else {
            self.set_video_status(i18n::t("video_not_found"));
            return;
        };
        if !upload
            .content_type
            .as_deref()
            .is_some_and(|mime| mime.starts_with("video/"))
        {
            self.set_video_status(i18n::t("video_not_found"));
            return;
        }
        let bytes = match self.session.client_mut().api_mut().media_blob(id) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.set_video_status(error);
                return;
            }
        };
        let path = match stage_video_file(&upload, &bytes) {
            Ok(path) => path,
            Err(error) => {
                self.set_video_status(error);
                return;
            }
        };
        match super::platform::open_video_file(&path) {
            Ok(()) => {
                let name = upload.filename.unwrap_or_else(|| upload.id.clone());
                self.set_video_status(i18n::t_arg("video_opened", "name", &name));
            }
            Err(error) => self.set_video_status(error),
        }
    }

    pub(super) fn render_video_viewer(
        &mut self,
        ctx: &egui::Context,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) {
        let Some(viewer) = self.video_viewer.as_ref() else {
            return;
        };
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            commands.push(Command::CloseVideoViewer);
            return;
        }
        let page_id = viewer.page.clone();
        let status = viewer.status.clone();
        let videos: Vec<FileUpload> = self
            .workspace
            .file_uploads
            .iter()
            .filter(|upload| {
                upload.page_id.as_deref() == Some(page_id.as_str())
                    && upload
                        .content_type
                        .as_deref()
                        .is_some_and(|mime| mime.starts_with("video/"))
            })
            .cloned()
            .collect();
        egui::Window::new("page_videos")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(
                metrics::VIDEO_DIALOG_WIDTH,
                metrics::VIDEO_DIALOG_HEIGHT,
            ))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(popover_frame_compact(palette))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(i18n::t("videos"))
                            .font(strong_font(metrics::FONT_DIALOG_TITLE))
                            .color(palette.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(primary_button_auto(&i18n::t("upload_video"), palette))
                            .clicked()
                        {
                            commands.push(Command::UploadPageVideo);
                        }
                    });
                });
                if let Some(status) = &status {
                    ui.label(
                        egui::RichText::new(status)
                            .size(metrics::FONT_CAPTION)
                            .color(palette.muted),
                    );
                }
                ui.separator();
                if videos.is_empty() {
                    ui.label(
                        egui::RichText::new(i18n::t("no_videos_page"))
                            .size(metrics::FONT_CAPTION)
                            .color(palette.muted),
                    );
                }
                crate::ui::autoscroll::ScrollArea::vertical()
                    .max_height(metrics::VIDEO_LIST_HEIGHT)
                    .show(ui, |ui| {
                        for upload in &videos {
                            let name = upload.filename.clone().unwrap_or_else(|| upload.id.clone());
                            let size = upload
                                .content_length
                                .map(|bytes| format!("{:.1} MB", bytes as f64 / 1_048_576.0))
                                .unwrap_or_default();
                            egui::Frame::NONE
                                .fill(palette.callout)
                                .corner_radius(CornerRadius::same(metrics::POPOVER_RADIUS))
                                .inner_margin(Margin::same(metrics::DIALOG_PADDING as i8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(&name)
                                                .size(metrics::FONT_ROW)
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            egui::RichText::new(size)
                                                .size(metrics::FONT_CAPTION)
                                                .color(palette.muted),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(primary_button_auto(
                                                        &i18n::t("play_video"),
                                                        palette,
                                                    ))
                                                    .clicked()
                                                {
                                                    commands.push(Command::PlayPageVideo(
                                                        upload.id.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(metrics::SPACE_6);
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add(primary_button_auto(&i18n::t("close"), palette))
                        .clicked()
                    {
                        commands.push(Command::CloseVideoViewer);
                    }
                });
            });
    }
}

/// Derive a safe staging filename from the stored upload metadata. Never uses
/// an arbitrary caller path.
fn safe_video_filename(upload: &FileUpload) -> String {
    let original = upload.filename.as_deref().unwrap_or(&upload.id);
    let extension = original
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| ext == "mp4" || ext == "webm")
        .unwrap_or_else(|| {
            if upload.content_type.as_deref() == Some(crate::media::WEBM_MIME) {
                "webm".to_string()
            } else {
                "mp4".to_string()
            }
        });
    let stem: String = original
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(original)
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let stem = if stem.is_empty() {
        "video".to_string()
    } else {
        stem
    };
    format!("{stem}.{extension}")
}

fn stage_video_file(upload: &FileUpload, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    if bytes.is_empty() {
        return Err(i18n::t("video_empty"));
    }
    if bytes.len() > MAX_VIDEO_BYTES {
        return Err(i18n::t("video_too_large"));
    }
    let directory = std::env::temp_dir().join("ion-of-notes-media");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not stage the video: {error}"))?;
    let path = directory.join(safe_video_filename(upload));
    std::fs::write(&path, bytes).map_err(|error| format!("Could not stage the video: {error}"))?;
    Ok(path)
}
