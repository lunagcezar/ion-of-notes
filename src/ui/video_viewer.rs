//! Desktop video viewer: lists validated page videos and opens one with the
//! operating system media handler (spec-352, ADR-021).

use egui::Vec2;

use crate::{
    i18n,
    model::FileUpload,
    ui::{
        app::IonOfNotesApp,
        commands::Command,
        constants as metrics,
        palette::{Palette, strong_font},
        widgets::{callout_card, centered_dialog, popover_frame_compact, primary_button_auto},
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
        &self,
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
        let busy = self.video_busy();
        let number_format = self
            .settings
            .device
            .number_format
            .unwrap_or(self.workspace.settings.number_format);
        let mut rows = self
            .workspace
            .file_uploads
            .iter()
            .filter(|upload| {
                upload.page_id.as_deref() == Some(viewer.page.as_str())
                    && upload
                        .content_type
                        .as_deref()
                        .is_some_and(|mime| mime.starts_with("video/"))
            })
            .map(VideoRow::from)
            .peekable();
        centered_dialog(
            "page_videos",
            Vec2::new(metrics::VIDEO_DIALOG_WIDTH, metrics::VIDEO_DIALOG_HEIGHT),
            popover_frame_compact(palette),
        )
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
            if let Some(status) = viewer.status.as_deref() {
                ui.label(
                    egui::RichText::new(status)
                        .size(metrics::FONT_CAPTION)
                        .color(palette.muted),
                );
            }
            ui.separator();
            if rows.peek().is_none() {
                ui.label(
                    egui::RichText::new(i18n::t("no_videos_page"))
                        .size(metrics::FONT_CAPTION)
                        .color(palette.muted),
                );
            }
            let play = i18n::t("play_video");
            crate::ui::autoscroll::ScrollArea::vertical()
                .max_height(metrics::VIDEO_LIST_HEIGHT)
                .show(ui, |ui| {
                    for row in rows {
                        if row.render(ui, palette, number_format, &play, busy) {
                            commands.push(Command::PlayPageVideo(row.id.to_owned()));
                        }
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

struct VideoRow<'a> {
    id: &'a str,
    name: &'a str,
    bytes: Option<u64>,
}

impl<'a> From<&'a FileUpload> for VideoRow<'a> {
    fn from(upload: &'a FileUpload) -> Self {
        let name = upload.filename.as_deref().unwrap_or(&upload.id);
        Self {
            id: &upload.id,
            name,
            bytes: upload.content_length,
        }
    }
}

impl VideoRow<'_> {
    fn render(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        number_format: crate::model::NumberFormat,
        play: &str,
        busy: bool,
    ) -> bool {
        callout_card(palette)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.name)
                            .size(metrics::FONT_ROW)
                            .color(palette.text),
                    );
                    if let Some(bytes) = self.bytes {
                        let mib = (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0;
                        let size = crate::ui::format::format_number(mib, number_format);
                        ui.label(
                            egui::RichText::new(i18n::t_arg("video_size_mb", "size", &size))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled(!busy, primary_button_auto(play, palette))
                            .clicked()
                    })
                    .inner
                })
                .inner
            })
            .inner
    }
}
