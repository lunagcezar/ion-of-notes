//! Private, profile-scoped staging for video opened by an external player.

use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

const SESSION_PREFIX: &str = "session-";
const STAGE_PREFIX: &str = "stage-";
const MARKER: &str = ".lease";
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const CLEANUP_LIMIT: usize = 256;

/// The staging phase that failed, retained as a contextual error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagingPhase {
    Validate,
    Root,
    Session,
    Stage,
    Write,
    Marker,
    Sweep,
}

impl std::fmt::Display for StagingPhase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Validate => "validate",
            Self::Root => "staging root",
            Self::Session => "session directory",
            Self::Stage => "stage directory",
            Self::Write => "media write",
            Self::Marker => "lease marker",
            Self::Sweep => "staging sweep",
        })
    }
}

/// One media-staging failure with its phase and underlying I/O error.
#[derive(Debug)]
pub struct StagingError {
    phase: StagingPhase,
    source: io::Error,
}

impl StagingError {
    pub fn phase(&self) -> StagingPhase {
        self.phase
    }
}

impl std::fmt::Display for StagingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed: {}", self.phase, self.source)
    }
}

impl std::error::Error for StagingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn contextual(phase: StagingPhase, source: io::Error) -> io::Error {
    io::Error::new(source.kind(), StagingError { phase, source })
}

/// Inspect the contextual phase of a failed staging operation.
pub fn staging_error(error: &io::Error) -> Option<StagingPhase> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<StagingError>())
        .map(StagingError::phase)
}

/// Staging location for one session within a local profile.
#[derive(Clone)]
pub struct MediaStaging {
    root: PathBuf,
    session: Uuid,
}

impl MediaStaging {
    pub fn new(root: PathBuf, session: Uuid) -> Self {
        Self { root, session }
    }

    /// Write one validated video under independently owned private directories.
    pub fn stage(&self, name: &str, mime: &str, bytes: &[u8]) -> io::Result<StagedVideo> {
        if bytes.is_empty() || bytes.len() > crate::media::MAX_VIDEO_BYTES {
            return Err(contextual(
                StagingPhase::Validate,
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "video has an invalid content length",
                ),
            ));
        }
        if let Some(parent) = self.root.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| contextual(StagingPhase::Root, error))?;
        }
        create_private_directory(&self.root, true)
            .map_err(|error| contextual(StagingPhase::Root, error))?;
        let session = self.root.join(format!("{SESSION_PREFIX}{}", self.session));
        create_private_directory(&session, true)
            .map_err(|error| contextual(StagingPhase::Session, error))?;
        let directory = session.join(format!("{STAGE_PREFIX}{}", Uuid::new_v4()));
        create_private_directory(&directory, false)
            .map_err(|error| contextual(StagingPhase::Stage, error))?;
        let staged = StagedVideo {
            path: directory.join(safe_video_filename(name, mime)),
            directory,
            session,
            handed_off: false,
        };
        create_private_file(&staged.path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|error| contextual(StagingPhase::Write, error))?;
        create_private_file(&staged.directory.join(MARKER))
            .map_err(|error| contextual(StagingPhase::Marker, error))?;
        Ok(staged)
    }

    /// Sweep a bounded number of staging entries. The clock is supplied by the caller.
    pub fn sweep(root: &Path, now: SystemTime) -> io::Result<usize> {
        Self::sweep_inner(root, now).map_err(|error| contextual(StagingPhase::Sweep, error))
    }

    fn sweep_inner(root: &Path, now: SystemTime) -> io::Result<usize> {
        let root_metadata = match fs::symlink_metadata(root) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error),
        };
        if !root_metadata.is_dir() || is_link(&root_metadata) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "media staging root is not a regular directory",
            ));
        }
        let mut remaining = CLEANUP_LIMIT;
        let mut removed = 0;
        for session in fs::read_dir(root)? {
            if remaining == 0 {
                break;
            }
            remaining -= 1;
            let session = session?.path();
            if !owned_directory(&session, SESSION_PREFIX) {
                continue;
            }
            let Ok(stages) = fs::read_dir(&session) else {
                continue;
            };
            for stage in stages {
                if remaining == 0 {
                    break;
                }
                remaining -= 1;
                let stage = stage?.path();
                if owned_directory(&stage, STAGE_PREFIX)
                    && expired(&stage, now)
                    && remove_staging_directory(&stage).is_ok()
                {
                    removed += 1;
                }
            }
            let _ = fs::remove_dir(&session);
        }
        Ok(removed)
    }
}

/// Unopened media is removed when this handle is dropped.
#[derive(Debug)]
pub struct StagedVideo {
    path: PathBuf,
    directory: PathBuf,
    session: PathBuf,
    handed_off: bool,
}

impl StagedVideo {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Keep media for the retention period only after the opener accepts it.
    pub fn hand_off(
        mut self,
        open: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        open(&self.path)?;
        self.handed_off = true;
        Ok(())
    }
}

impl Drop for StagedVideo {
    fn drop(&mut self) {
        if !self.handed_off {
            let _ = fs::remove_file(&self.path);
            let _ = fs::remove_file(self.directory.join(MARKER));
            let _ = fs::remove_dir(&self.directory);
            let _ = fs::remove_dir(&self.session);
        }
    }
}

fn create_private_directory(path: &Path, reusable: bool) -> io::Result<()> {
    let builder = DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    let created = match builder.create(path) {
        Ok(()) => true,
        Err(error) if reusable && error.kind() == io::ErrorKind::AlreadyExists => false,
        Err(error) => return Err(error),
    };
    let result = (|| {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "media staging directory is a link or not a directory",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        }
        #[cfg(windows)]
        crate::remote::windows_acl::restrict_to_current_user(path)?;
        Ok(())
    })();
    if result.is_err() && created {
        let _ = fs::remove_dir(path);
    }
    result
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    crate::remote::windows_acl::restrict_to_current_user(path)?;
    Ok(file)
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn owned_directory(path: &Path, prefix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(prefix))
        .and_then(|id| Uuid::parse_str(id).ok())
        .is_some()
        && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir() && !is_link(&metadata))
}

fn expired(stage: &Path, now: SystemTime) -> bool {
    let metadata = match fs::symlink_metadata(stage.join(MARKER)) {
        Ok(marker) if marker.is_file() && !is_link(&marker) => marker,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let Ok(directory) = fs::symlink_metadata(stage) else {
                return false;
            };
            directory
        }
        _ => return false,
    };
    metadata
        .modified()
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age >= RETENTION)
}

fn remove_staging_directory(stage: &Path) -> io::Result<()> {
    let mut media = None;
    let mut marker = None;
    for entry in fs::read_dir(stage)? {
        let path = entry?.path();
        let metadata = fs::symlink_metadata(&path)?;
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let destination = if file == MARKER {
            &mut marker
        } else {
            &mut media
        };
        if !metadata.is_file()
            || is_link(&metadata)
            || destination.is_some()
            || (file != MARKER
                && !(file.starts_with("video-")
                    && (file.ends_with(".mp4") || file.ends_with(".webm"))))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unrecognized media staging entry",
            ));
        }
        *destination = Some(path);
    }
    for file in [media, marker].into_iter().flatten() {
        fs::remove_file(file)?;
    }
    fs::remove_dir(stage)
}

fn safe_video_filename(name: &str, mime: &str) -> String {
    let extension = if mime == crate::media::WEBM_MIME {
        "webm"
    } else {
        "mp4"
    };
    let stem: String = name
        .rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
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
    let stem = if stem.is_empty() { "recording" } else { &stem };
    format!("video-{stem}.{extension}")
}
