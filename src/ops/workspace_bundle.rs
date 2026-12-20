//! Offline single-node SQLite backups with their externally stored uploads.

use super::{OperationKind, OpsError, OpsErrorKind, OpsPhase, backup_sqlite, verify_backup_inner};
use crate::model::{UploadStatus, now_iso};
use crate::store::sqlite::BackupSnapshot;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File};
use std::io;
use std::path::{Path, PathBuf};

const FORMAT_VERSION: u32 = 1;
const DATABASE: &str = "database.sqlite3";
const UPLOADS: &str = "uploads";
const MANIFEST: &str = "manifest.json";

#[derive(Deserialize, Serialize)]
struct Manifest {
    format_version: u32,
    schema_version: u32,
    workspace_revision: u64,
    created_at: String,
    database: FileIntegrity,
    uploads: BTreeMap<String, FileIntegrity>,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct FileIntegrity {
    bytes: u64,
    sha256: String,
}

/// Back up an initialized SQLite workspace. Stop all writers before calling.
/// The source upload directory is the one used by the running server.
pub fn backup_workspace(
    database: &Path,
    uploads: &Path,
    destination: &Path,
) -> Result<(), OpsError> {
    let operation = OperationKind::BackupWorkspace;
    let stage = OwnedDirectory::staging_for(destination).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "create workspace backup staging directory",
            error,
        )
    })?;
    let staged_database = stage.path.join(DATABASE);
    backup_sqlite(database, &staged_database)?;
    File::options()
        .write(true)
        .open(&staged_database)
        .and_then(|file| file.sync_all())
        .map_err(|error| {
            error_for(
                OpsPhase::Snapshot,
                OpsErrorKind::PersistenceFailed,
                operation,
                "sync staged database backup",
                error,
            )
        })?;
    let snapshot = verify_backup_inner(&staged_database, operation, OpsPhase::Verification)?;
    let staged_uploads = stage.path.join(UPLOADS);
    fs::create_dir(&staged_uploads).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "create staged uploads directory",
            error,
        )
    })?;
    let mut upload_integrity = BTreeMap::new();
    for (id, declared_size) in required_uploads(&snapshot, operation)? {
        let source = uploads.join(id);
        if !source.is_file() {
            return Err(OpsError::new(
                operation,
                OpsPhase::UploadCopy,
                OpsErrorKind::MissingContent,
                io::ErrorKind::NotFound,
                format!("missing upload body {id}"),
            ));
        }
        let integrity = copy_file(
            &source,
            &staged_uploads.join(id),
            operation,
            OpsPhase::UploadCopy,
        )?;
        if declared_size.is_some_and(|size| size != integrity.bytes) {
            return Err(OpsError::new(
                operation,
                OpsPhase::UploadCopy,
                OpsErrorKind::IntegrityMismatch,
                io::ErrorKind::InvalidData,
                format!("stored size does not match upload {id}"),
            ));
        }
        upload_integrity.insert(id.to_owned(), integrity);
    }
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        schema_version: snapshot.schema_version,
        workspace_revision: snapshot.workspace_revision,
        created_at: now_iso(),
        database: integrity(&staged_database, operation, OpsPhase::Manifest)?,
        uploads: upload_integrity,
    };
    let file = File::create_new(stage.path.join(MANIFEST)).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            operation,
            "create workspace bundle manifest",
            error,
        )
    })?;
    serde_json::to_writer_pretty(&file, &manifest).map_err(|error| {
        OpsError::new(
            operation,
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            io::ErrorKind::Other,
            format!("write workspace bundle manifest: {error}"),
        )
    })?;
    file.sync_all().map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            operation,
            "sync workspace bundle manifest",
            error,
        )
    })?;
    stage
        .publish(destination, &[DATABASE, UPLOADS, MANIFEST])
        .map_err(|error| {
            error_for(
                OpsPhase::Publication,
                OpsErrorKind::PublicationFailed,
                operation,
                "publish workspace backup",
                error,
            )
        })
}

/// Verify a workspace bundle and restore it to a fresh server data directory.
pub fn restore_workspace(bundle: &Path, destination: &Path) -> Result<(), OpsError> {
    let operation = OperationKind::RestoreWorkspace;
    let manifest_file = open_regular(&bundle.join(MANIFEST), operation, OpsPhase::Manifest)?;
    let manifest: Manifest = serde_json::from_reader(manifest_file).map_err(|error| {
        OpsError::new(
            operation,
            OpsPhase::Manifest,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            format!("invalid workspace bundle manifest: {error}"),
        )
    })?;
    if manifest.format_version != FORMAT_VERSION {
        return Err(OpsError::new(
            operation,
            OpsPhase::Manifest,
            OpsErrorKind::UnsupportedFormat,
            io::ErrorKind::InvalidData,
            format!(
                "unsupported workspace bundle format {} (supported: {FORMAT_VERSION})",
                manifest.format_version
            ),
        ));
    }
    let stage = OwnedDirectory::staging_for(destination).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "create workspace restore staging directory",
            error,
        )
    })?;
    let staged_database = stage.path.join(DATABASE);
    if copy_file(
        &bundle.join(DATABASE),
        &staged_database,
        operation,
        OpsPhase::Verification,
    )? != manifest.database
    {
        return Err(OpsError::new(
            operation,
            OpsPhase::Verification,
            OpsErrorKind::IntegrityMismatch,
            io::ErrorKind::InvalidData,
            "database integrity does not match the manifest",
        ));
    }
    let snapshot = verify_backup_inner(&staged_database, operation, OpsPhase::Verification)?;
    if snapshot.schema_version != manifest.schema_version
        || snapshot.workspace_revision != manifest.workspace_revision
    {
        return Err(OpsError::new(
            operation,
            OpsPhase::Verification,
            OpsErrorKind::IntegrityMismatch,
            io::ErrorKind::InvalidData,
            "database snapshot does not match the manifest",
        ));
    }
    let expected = required_uploads(&snapshot, operation)?;
    if expected.len() != manifest.uploads.len() {
        return Err(OpsError::new(
            operation,
            OpsPhase::Verification,
            OpsErrorKind::IntegrityMismatch,
            io::ErrorKind::InvalidData,
            "upload inventory does not match the manifest",
        ));
    }
    let bundle_uploads = bundle.join(UPLOADS);
    let upload_metadata = fs::symlink_metadata(&bundle_uploads).map_err(|error| {
        error_for(
            OpsPhase::SourceCheck,
            OpsErrorKind::MissingContent,
            operation,
            "inspect bundle uploads directory",
            error,
        )
    })?;
    if !upload_metadata.is_dir() {
        return Err(OpsError::new(
            operation,
            OpsPhase::SourceCheck,
            OpsErrorKind::MissingContent,
            io::ErrorKind::InvalidData,
            "bundle uploads must be a directory",
        ));
    }
    let staged_uploads = stage.path.join(UPLOADS);
    fs::create_dir(&staged_uploads).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "create restored uploads directory",
            error,
        )
    })?;
    for (id, declared_size) in expected {
        let entry = manifest.uploads.get(id).ok_or_else(|| {
            OpsError::new(
                operation,
                OpsPhase::Verification,
                OpsErrorKind::MissingContent,
                io::ErrorKind::NotFound,
                format!("upload {id} missing from manifest"),
            )
        })?;
        let source = bundle_uploads.join(id);
        if !source.is_file() {
            return Err(OpsError::new(
                operation,
                OpsPhase::UploadCopy,
                OpsErrorKind::MissingContent,
                io::ErrorKind::NotFound,
                format!("missing upload body {id}"),
            ));
        }
        let actual = copy_file(
            &source,
            &staged_uploads.join(id),
            operation,
            OpsPhase::UploadCopy,
        )?;
        if actual != *entry || declared_size.is_some_and(|size| size != actual.bytes) {
            return Err(OpsError::new(
                operation,
                OpsPhase::UploadCopy,
                OpsErrorKind::IntegrityMismatch,
                io::ErrorKind::InvalidData,
                format!("upload {id} integrity check failed"),
            ));
        }
    }
    stage
        .publish(destination, &[UPLOADS, DATABASE])
        .map_err(|error| {
            error_for(
                OpsPhase::Publication,
                OpsErrorKind::PublicationFailed,
                operation,
                "publish restored workspace",
                error,
            )
        })
}

fn required_uploads(
    snapshot: &BackupSnapshot,
    operation: OperationKind,
) -> Result<BTreeMap<&str, Option<u64>>, OpsError> {
    let mut required = BTreeMap::new();
    for upload in &snapshot.uploads {
        if upload.status != UploadStatus::Uploaded {
            continue;
        }
        let id = upload.id.as_str();
        if id.is_empty()
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            || required.insert(id, upload.content_length).is_some()
        {
            return Err(OpsError::new(
                operation,
                OpsPhase::Verification,
                OpsErrorKind::InvalidDatabase,
                io::ErrorKind::InvalidData,
                "invalid or duplicate ID for a completed upload",
            ));
        }
    }
    Ok(required)
}

fn error_for(
    phase: OpsPhase,
    kind: OpsErrorKind,
    operation: OperationKind,
    context: &str,
    error: io::Error,
) -> OpsError {
    if error.kind() == io::ErrorKind::NotFound && kind != OpsErrorKind::MissingContent {
        return OpsError::from_io(
            operation,
            phase,
            OpsErrorKind::MissingSource,
            context,
            error,
        );
    }
    OpsError::from_io(operation, phase, kind, context, error)
}

fn open_regular(path: &Path, operation: OperationKind, phase: OpsPhase) -> Result<File, OpsError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        error_for(
            phase,
            if error.kind() == io::ErrorKind::NotFound {
                OpsErrorKind::MissingContent
            } else {
                OpsErrorKind::InvalidInput
            },
            operation,
            &format!("read {}", path.display()),
            error,
        )
    })?;
    if !metadata.is_file() {
        return Err(OpsError::new(
            operation,
            phase,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            format!("expected regular file at {}", path.display()),
        ));
    }
    File::open(path).map_err(|error| {
        error_for(
            phase,
            OpsErrorKind::InvalidInput,
            operation,
            "open file",
            error,
        )
    })
}

fn integrity(
    path: &Path,
    operation: OperationKind,
    phase: OpsPhase,
) -> Result<FileIntegrity, OpsError> {
    let mut digest = Sha256::new();
    let mut file = open_regular(path, operation, phase)?;
    let bytes = io::copy(&mut file, &mut digest).map_err(|error| {
        error_for(
            phase,
            OpsErrorKind::PersistenceFailed,
            operation,
            "hash workspace file",
            error,
        )
    })?;
    Ok(FileIntegrity {
        bytes,
        sha256: format!("{:x}", digest.finalize()),
    })
}

fn copy_file(
    source: &Path,
    destination: &Path,
    operation: OperationKind,
    phase: OpsPhase,
) -> Result<FileIntegrity, OpsError> {
    let mut input = open_regular(source, operation, phase)?;
    let mut output = File::create_new(destination).map_err(|error| {
        error_for(
            phase,
            OpsErrorKind::StagingFailed,
            operation,
            "create staged upload file",
            error,
        )
    })?;
    io::copy(&mut input, &mut output).map_err(|error| {
        error_for(
            phase,
            OpsErrorKind::StagingFailed,
            operation,
            "copy workspace file",
            error,
        )
    })?;
    output.sync_all().map_err(|error| {
        error_for(
            phase,
            OpsErrorKind::PersistenceFailed,
            operation,
            "sync staged upload file",
            error,
        )
    })?;
    integrity(destination, operation, phase)
}

pub(super) struct OwnedDirectory {
    pub(super) path: PathBuf,
    published: bool,
}

impl OwnedDirectory {
    fn create(path: PathBuf) -> io::Result<Self> {
        let directory = DirBuilder::new();
        #[cfg(unix)]
        let directory = {
            use std::os::unix::fs::DirBuilderExt;
            let mut directory = directory;
            directory.mode(0o700);
            directory
        };
        directory.create(&path)?;
        Ok(Self {
            path,
            published: false,
        })
    }

    pub(super) fn staging_for(destination: &Path) -> io::Result<Self> {
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        Self::create(parent.join(format!(".ion-workspace-{}", uuid::Uuid::new_v4())))
    }

    fn publish(self, destination: &Path, entries: &[&str]) -> io::Result<()> {
        // Exclusively reserve the destination, including when another operator
        // publishes to the same path. The last entry is the completion marker.
        let mut target = Self::create(destination.to_path_buf())?;
        for entry in entries {
            fs::rename(self.path.join(entry), target.path.join(entry))?;
        }
        target.published = true;
        Ok(())
    }
}

impl Drop for OwnedDirectory {
    fn drop(&mut self) {
        if !self.published
            && let Err(error) = fs::remove_dir_all(&self.path)
        {
            tracing::warn!(path = %self.path.display(), %error, "workspace backup staging cleanup failed");
        }
    }
}
