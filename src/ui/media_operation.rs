//! Worker-owned video transfers and session-scoped completion handling.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crate::app::DesktopApi;
use crate::client::{Client, UploadedVideo};
use crate::i18n;
use crate::media::MAX_VIDEO_BYTES;
use crate::model::{FileUpload, UploadStatus};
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
    Play(Box<FileUpload>),
}

pub(super) enum VideoOutcome {
    Uploaded(UploadedVideo),
    Playback(StagedVideo),
}

pub(super) struct VideoJob {
    operation: VideoOperation,
    result: Receiver<Result<VideoOutcome, String>>,
}

impl VideoOperation {
    pub(super) fn working_label(&self) -> &'static str {
        match self.task {
            VideoTask::Upload(_) => "Uploading video…",
            VideoTask::Play(_) => "Preparing video playback…",
        }
    }

    pub(super) fn run_local(self, client: &mut Client<DesktopApi>) -> Result<VideoOutcome, String> {
        self.run(client, |client, id| client.api_mut().media_blob(id))
    }

    fn run<A: RequestTransport>(
        self,
        client: &mut Client<A>,
        download: impl FnOnce(&mut Client<A>, &str) -> Result<Vec<u8>, String>,
    ) -> Result<VideoOutcome, String> {
        match self.task {
            VideoTask::Upload(path) => {
                let bytes = read_video(&path)?;
                client
                    .upload_video_v2(&bytes, Some(&self.page))
                    .map(VideoOutcome::Uploaded)
                    .map_err(|error| error.to_string())
            }
            VideoTask::Play(upload) => {
                let bytes = download(client, &upload.id)?;
                StagedVideo::write(&upload, &bytes).map(VideoOutcome::Playback)
            }
        }
    }
}

impl IonOfNotesApp {
    pub(in crate::ui) fn upload_page_video(&mut self) {
        if self.video_busy() || self.shutdown.is_active() {
            return;
        }
        if let Some(path) = super::platform::pick_file(&[("Video", &["mp4", "webm"])]) {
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
            self.queue_video(page, VideoTask::Play(Box::new(upload.clone())));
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
                let result = work.run(&mut client, |client, id| {
                    client.api().download_media_blob(id)
                });
                let _ = complete.send(result);
            });
        match started {
            Ok(_) => {
                self.set_video_status(&operation.page, i18n::ui_text(operation.working_label()));
                self.video_job = Some(VideoJob { operation, result });
                true
            }
            Err(error) => {
                self.set_video_status(&operation.page, error.to_string());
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
            Ok(VideoOutcome::Uploaded(video)) => {
                self.record_video_upload(&operation.page, &video);
                i18n::t_arg("video_uploaded", "name", &video.name)
            }
            Ok(VideoOutcome::Playback(video)) => match video.open() {
                Ok(name) => i18n::t_arg("video_opened", "name", &name),
                Err(error) => i18n::t_arg("video_retry_playback", "detail", &error),
            },
            Err(error) if matches!(operation.task, VideoTask::Play(_)) => {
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

    fn record_video_upload(&mut self, page: &str, video: &UploadedVideo) {
        let now = crate::model::now_iso();
        let record = FileUpload {
            object: "file_upload".into(),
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
            page_id: Some(page.to_string()),
        };
        for workspace in [&mut self.workspace, &mut self.last_committed] {
            if !workspace
                .file_uploads
                .iter()
                .any(|upload| upload.id == video.id)
            {
                workspace.file_uploads.push(record.clone());
            }
        }
    }
}

fn read_video(path: &Path) -> Result<Vec<u8>, String> {
    let read_error = |error: std::io::Error| format!("Could not read the video: {error}");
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

/// Staged bytes are discarded unless the active desktop hands them to a player.
pub(super) struct StagedVideo {
    path: PathBuf,
    directory: PathBuf,
    name: String,
    handed_off: bool,
}

impl StagedVideo {
    fn write(upload: &FileUpload, bytes: &[u8]) -> Result<Self, String> {
        validate_length(bytes.len() as u64)?;
        let stage_error = |error: std::io::Error| format!("Could not stage the video: {error}");
        let root = std::env::temp_dir().join("ion-of-notes-media");
        fs::create_dir_all(&root).map_err(stage_error)?;
        let directory = root.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&directory).map_err(stage_error)?;
        let stage = Self {
            path: directory.join(safe_video_filename(upload)),
            directory,
            name: upload.filename.as_deref().unwrap_or(&upload.id).to_string(),
            handed_off: false,
        };
        fs::write(&stage.path, bytes).map_err(stage_error)?;
        Ok(stage)
    }

    fn open(mut self) -> Result<String, String> {
        super::platform::open_video_file(&self.path)?;
        self.handed_off = true;
        Ok(std::mem::take(&mut self.name))
    }
}

impl Drop for StagedVideo {
    fn drop(&mut self) {
        if !self.handed_off {
            let _ = fs::remove_file(&self.path);
            let _ = fs::remove_dir(&self.directory);
        }
    }
}

fn safe_video_filename(upload: &FileUpload) -> String {
    let original = upload.filename.as_deref().unwrap_or(&upload.id);
    let extension = if upload.content_type.as_deref() == Some(crate::media::WEBM_MIME) {
        "webm"
    } else {
        "mp4"
    };
    let stem: String = original
        .rsplit_once('.')
        .map_or(original, |(stem, _)| stem)
        .chars()
        .take(64)
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let stem = if stem.is_empty() { "video" } else { &stem };
    format!("{stem}.{extension}")
}
