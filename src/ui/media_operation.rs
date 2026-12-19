//! Worker-owned video transfers and session-scoped completion handling.

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crate::app::DesktopApi;
use crate::app::media_staging::{MediaStaging, StagedVideo};
use crate::client::{Client, ConfirmedVideoUpload, MediaTransport};
use crate::i18n;
use crate::media::MAX_VIDEO_BYTES;
use crate::model::FileUpload;
use crate::server::RequestTransport;

use super::app::IonOfNotesApp;
use super::workspace_operation::WorkspaceOperation;

#[derive(Clone)]
pub(super) struct VideoOperation {
    session: String,
    pub(super) page: String,
    task: VideoTask,
}

#[derive(Clone)]
enum VideoTask {
    Upload(PathBuf),
    Play {
        upload: Box<FileUpload>,
        staging: MediaStaging,
    },
}

pub(super) enum VideoOutcome {
    Uploaded(Box<ConfirmedVideoUpload>),
    Playback { video: StagedVideo, name: String },
}

pub(super) struct VideoJob {
    operation: VideoOperation,
    result: Receiver<Result<VideoOutcome, String>>,
}

impl VideoOperation {
    pub(super) fn working_label(&self) -> &'static str {
        match self.task {
            VideoTask::Upload(_) => "Uploading video…",
            VideoTask::Play { .. } => "Preparing video playback…",
        }
    }

    pub(super) fn run_local(self, client: &mut Client<DesktopApi>) -> Result<VideoOutcome, String> {
        self.run(client)
    }

    fn run<A: RequestTransport + MediaTransport>(
        self,
        client: &mut Client<A>,
    ) -> Result<VideoOutcome, String> {
        match self.task {
            VideoTask::Upload(path) => {
                let bytes = read_video(&path)?;
                client
                    .upload_video_with_record_v2(&bytes, Some(&self.page))
                    .map(|upload| VideoOutcome::Uploaded(Box::new(upload)))
                    .map_err(|error| {
                        i18n::t_arg("video_upload_failed", "detail", &error.to_string())
                    })
            }
            VideoTask::Play { upload, staging } => {
                let bytes = client
                    .download_video(&upload.id)
                    .map_err(|error| error.to_string())?;
                let mime = upload
                    .content_type
                    .as_deref()
                    .unwrap_or(crate::media::MP4_MIME);
                let name = upload.filename.unwrap_or(upload.id);
                let video = staging.stage(&name, mime, &bytes).map_err(|error| {
                    i18n::t_arg("video_stage_failed", "detail", &error.to_string())
                })?;
                Ok(VideoOutcome::Playback { video, name })
            }
        }
    }
}

impl IonOfNotesApp {
    pub(in crate::ui) fn upload_page_video(&mut self) {
        if self.video_busy() || self.shutdown.is_active() {
            return;
        }
        if let Some(path) = super::platform::pick_file(&[(&i18n::t("videos"), &["mp4", "webm"])]) {
            self.upload_video_from_path(path);
        }
    }

    /// Queue a video selected by the native dialog or by a desktop caller.
    pub fn upload_video_from_path(&mut self, path: PathBuf) -> bool {
        let page = self
            .video_viewer
            .as_ref()
            .map_or_else(|| self.current_page.clone(), |viewer| viewer.page.clone());
        self.queue_video(page, VideoTask::Upload(path))
    }

    pub(in crate::ui) fn play_page_video(&mut self, id: &str) {
        if self.video_busy() || self.shutdown.is_active() {
            return;
        }
        let upload = self.workspace.file_uploads.iter().find(|upload| {
            upload.id == id
                && upload
                    .content_type
                    .as_deref()
                    .is_some_and(|mime| mime.starts_with("video/"))
        });
        if let Some(upload) = upload {
            let page = upload
                .page_id
                .clone()
                .unwrap_or_else(|| self.current_page.clone());
            let session = uuid::Uuid::parse_str(&self.collaboration.session)
                .expect("the desktop collaboration session is a UUID");
            let staging = MediaStaging::new(self.desktop_session.media_staging_root(), session);
            self.queue_video(
                page,
                VideoTask::Play {
                    upload: Box::new(upload.clone()),
                    staging,
                },
            );
        } else {
            self.set_video_status(&self.current_page.clone(), i18n::t("video_not_found"));
        }
    }

    fn queue_video(&mut self, page: String, task: VideoTask) -> bool {
        if self.video_busy() || self.shutdown.is_active() || self.workspace.page(&page).is_none() {
            return false;
        }
        let operation = VideoOperation {
            session: self.collaboration.session.clone(),
            page,
            task,
        };
        let DesktopApi::Remote(remote) = self.session.client().api() else {
            return self.begin_workspace_operation(WorkspaceOperation::Video(operation));
        };
        let rest = remote.rest();
        let token = rest.token().to_owned();
        let work = operation.clone();
        let (complete, result) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("desktop-video".into())
            .spawn(move || {
                let mut client = Client::with_token(rest, token);
                let result = work.run(&mut client);
                let _ = complete.send(result);
            });
        match started {
            Ok(_) => {
                self.set_video_status(&operation.page, i18n::ui_text(operation.working_label()));
                self.video_job = Some(VideoJob { operation, result });
                true
            }
            Err(error) => {
                self.set_video_status(
                    &operation.page,
                    i18n::t_arg("video_start_failed", "detail", &error.to_string()),
                );
                false
            }
        }
    }

    pub(super) fn video_busy(&self) -> bool {
        self.video_job.is_some() || self.shutdown.has_video_operation()
    }

    pub(super) fn poll_video(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.video_job else { return };
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(30));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(i18n::t("video_worker_stopped")),
        };
        if let Some(job) = self.video_job.take() {
            self.finish_video(job.operation, result);
        }
    }

    pub(super) fn finish_video(
        &mut self,
        operation: VideoOperation,
        result: Result<VideoOutcome, String>,
    ) {
        if operation.session != self.collaboration.session
            || self.workspace.page(&operation.page).is_none()
        {
            return;
        }
        let message = match result {
            Ok(VideoOutcome::Uploaded(video)) => match video.record {
                Ok(record) => {
                    self.record_video_upload(record);
                    i18n::t_arg("video_uploaded", "name", &video.receipt.name)
                }
                Err(error) => {
                    i18n::t_arg("video_metadata_unavailable", "detail", &error.to_string())
                }
            },
            Ok(VideoOutcome::Playback { video, name }) => {
                match video.hand_off(super::platform::open_video_file) {
                    Ok(()) => i18n::t_arg("video_opened", "name", &name),
                    Err(error) => i18n::t_arg("video_retry_playback", "detail", &error),
                }
            }
            Err(error) if matches!(operation.task, VideoTask::Play { .. }) => {
                i18n::t_arg("video_retry_playback", "detail", &error)
            }
            Err(error) => error,
        };
        self.set_video_status(&operation.page, message);
    }

    fn set_video_status(&mut self, page: &str, message: String) {
        if let Some(viewer) = self
            .video_viewer
            .as_mut()
            .filter(|viewer| viewer.page == page)
        {
            viewer.status = Some(message);
        } else if self.current_page == page {
            self.page_status = Some(message);
        }
    }

    fn record_video_upload(&mut self, record: FileUpload) {
        for workspace in [&mut self.workspace, &mut self.last_committed] {
            if let Some(upload) = workspace
                .file_uploads
                .iter_mut()
                .find(|upload| upload.id == record.id)
            {
                upload.clone_from(&record);
            } else {
                workspace.file_uploads.push(record.clone());
            }
        }
    }
}

fn read_video(path: &Path) -> Result<Vec<u8>, String> {
    let read_error =
        |error: std::io::Error| i18n::t_arg("video_read_failed", "detail", &error.to_string());
    let metadata = path.metadata().map_err(read_error)?;
    if !metadata.is_file() {
        return Err(i18n::t("video_not_found"));
    }
    validate_length(metadata.len())?;
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(read_error)?
        .take(MAX_VIDEO_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    validate_length(bytes.len() as u64)?;
    Ok(bytes)
}

fn validate_length(bytes: u64) -> Result<(), String> {
    if bytes == 0 {
        return Err(i18n::t("video_empty"));
    }
    if bytes > MAX_VIDEO_BYTES as u64 {
        return Err(i18n::t("video_too_large"));
    }
    Ok(())
}
