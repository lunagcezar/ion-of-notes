//! Desktop video viewer: lists validated page videos and opens one with the
//! operating system media handler (spec-352, ADR-021).

use egui::{Align2, CornerRadius, Margin, Vec2};

use crate::{
    i18n,
    model::FileUpload,
    ui::{
        app::IonOfNotesApp,
        commands::Command,
        constants as metrics,
        palette::{Palette, strong_font},
        widgets::{popover_frame_compact, primary_button_auto},
    },
};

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
        let busy = self.video_busy();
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
                            .add_enabled(
                                !busy,
                                primary_button_auto(&i18n::t("upload_video"), palette),
                            )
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
                                                    .add_enabled(
                                                        !busy,
                                                        primary_button_auto(
                                                            &i18n::t("play_video"),
                                                            palette,
                                                        ),
                                                    )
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
