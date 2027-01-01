//! Offline single-node SQLite backups with their externally stored uploads.

use super::{
    OperationKind, OpsError, OpsErrorKind, OpsPhase, StorageLock, backup_sqlite,
    lock_path_for_uploads, sync_directory, verify_backup_inner,
};
use crate::model::{BlockKind, UploadStatus, now_iso};
use crate::store::sqlite::BackupSnapshot;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const FORMAT_VERSION: u32 = 1;
const DATABASE: &str = "database.sqlite3";
const UPLOADS: &str = "uploads";
const MANIFEST: &str = "manifest.json";
const COMPLETION_MARKER: &str = "COMMITTED";
const MARKER_CONTENT: &[u8] = b"COMMITTED\n";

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
    let lock_path = lock_path_for_uploads(uploads);
    let _storage_lock = StorageLock::shared(&lock_path).map_err(|error| {
        error_for(
            OpsPhase::Snapshot,
            OpsErrorKind::PersistenceFailed,
            operation,
            "lock upload storage for backup",
            error,
        )
    })?;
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
    restrict_private_file(&staged_database).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "restrict staged database backup",
            error,
        )
    })?;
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
    restrict_private_directory(&staged_uploads).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "restrict staged uploads directory",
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
    let mut file = create_private_file(&stage.path.join(MANIFEST)).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            operation,
            "create workspace bundle manifest",
            error,
        )
    })?;
    serde_json::to_writer_pretty(&mut file, &manifest).map_err(|error| {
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
    drop(file);
    sync_directory(&staged_uploads).map_err(|error| {
        error_for(
            OpsPhase::UploadCopy,
            OpsErrorKind::PersistenceFailed,
            operation,
            "sync staged uploads directory",
            error,
        )
    })?;
    write_completion_marker(&stage.path, operation)?;
    stage
        .publish(
            destination,
            &[DATABASE, UPLOADS, MANIFEST, COMPLETION_MARKER],
        )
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
    validate_completion_marker(bundle, operation)?;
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
    restrict_private_directory(&staged_uploads).map_err(|error| {
        error_for(
            OpsPhase::Staging,
            OpsErrorKind::StagingFailed,
            operation,
            "restrict restored uploads directory",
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
    verify_restored_workspace_semantics(&staged_database, &staged_uploads, operation)?;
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

fn verify_restored_workspace_semantics(
    database: &Path,
    uploads: &Path,
    operation: OperationKind,
) -> Result<(), OpsError> {
    use std::collections::HashSet;
    let (workspace, _) = crate::store::sqlite::SqliteStore::load_snapshot_read_only(database)
        .map_err(|error| {
            OpsError::new(
                operation,
                OpsPhase::Verification,
                OpsErrorKind::InvalidDatabase,
                error.kind(),
                format!("load restored workspace for semantic verification: {error}"),
            )
        })?;
    let integrity_error = |message: &str| {
        OpsError::new(
            operation,
            OpsPhase::Verification,
            OpsErrorKind::IntegrityMismatch,
            io::ErrorKind::InvalidData,
            message,
        )
    };
    if !workspace.revision_digest.is_empty()
        && workspace.compute_revision_digest() != workspace.revision_digest
    {
        return Err(integrity_error(
            "restored workspace content does not match its revision digest",
        ));
    }
    let page_ids: HashSet<&str> = workspace
        .pages
        .iter()
        .map(|page| page.id.as_str())
        .collect();
    if page_ids.len() != workspace.pages.len() {
        return Err(integrity_error(
            "restored workspace contains duplicate page IDs",
        ));
    }
    fn check_markers(blocks: &[crate::model::Block], page_ids: &HashSet<&str>) -> bool {
        blocks.iter().all(|block| {
            (block.kind != BlockKind::ChildPage || page_ids.contains(block.text.as_str()))
                && check_markers(&block.children, page_ids)
        })
    }
    for page in &workspace.pages {
        if let Some(parent) = page.parent.as_deref() {
            if parent == page.id || !page_ids.contains(parent) {
                return Err(integrity_error(
                    "restored page has an invalid or missing parent reference",
                ));
            }
            if !page.trashed
                && workspace
                    .page(parent)
                    .is_some_and(|parent_page| parent_page.trashed)
            {
                return Err(integrity_error("restored active page has a trashed parent"));
            }
        }
        if !check_markers(&page.blocks, &page_ids) {
            return Err(integrity_error(
                "restored page has a ChildPage marker pointing to a missing page",
            ));
        }
    }
    let upload_ids: HashSet<&str> = workspace
        .file_uploads
        .iter()
        .map(|upload| upload.id.as_str())
        .collect();
    for upload in &workspace.file_uploads {
        if upload.status == UploadStatus::Uploaded {
            if upload.id.is_empty() || upload.id.contains('/') || upload.id.contains('\\') {
                return Err(integrity_error("restored upload has an invalid ID"));
            }
            if !uploads.join(&upload.id).is_file() {
                return Err(integrity_error("restored completed upload body is missing"));
            }
        }
    }
    for comment in &workspace.comments {
        for attachment in &comment.attachments {
            if let crate::model::FileObject::FileUpload { id } = &attachment.file {
                if !upload_ids.contains(id.as_str()) || !uploads.join(id).is_file() {
                    return Err(integrity_error(
                        "restored comment attachment references a missing upload",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn validate_completion_marker(bundle: &Path, operation: OperationKind) -> Result<(), OpsError> {
    let path = bundle.join(COMPLETION_MARKER);
    let metadata = fs::symlink_metadata(&path).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            if error.kind() == io::ErrorKind::NotFound {
                OpsErrorKind::MissingContent
            } else {
                OpsErrorKind::InvalidInput
            },
            operation,
            "validate workspace bundle completion marker",
            error,
        )
    })?;
    if !metadata.is_file() {
        return Err(OpsError::new(
            operation,
            OpsPhase::Manifest,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            "workspace bundle is incomplete: COMMITTED completion marker is not a regular file",
        ));
    }
    let content = fs::read(&path).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::InvalidInput,
            operation,
            "read workspace bundle completion marker",
            error,
        )
    })?;
    if content != MARKER_CONTENT {
        return Err(OpsError::new(
            operation,
            OpsPhase::Manifest,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            "workspace bundle is incomplete or has an invalid COMMITTED completion marker",
        ));
    }
    Ok(())
}

fn write_completion_marker(directory: &Path, operation: OperationKind) -> Result<(), OpsError> {
    let path = directory.join(COMPLETION_MARKER);
    let mut file = create_private_file(&path).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            operation,
            "create workspace bundle completion marker",
            error,
        )
    })?;
    file.write_all(MARKER_CONTENT).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::StagingFailed,
            operation,
            "write workspace bundle completion marker",
            error,
        )
    })?;
    file.sync_all().map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::PersistenceFailed,
            operation,
            "sync workspace bundle completion marker",
            error,
        )
    })?;
    drop(file);
    sync_directory(directory).map_err(|error| {
        error_for(
            OpsPhase::Manifest,
            OpsErrorKind::PersistenceFailed,
            operation,
            "sync workspace bundle staging directory",
            error,
        )
    })
}

fn restrict_private_file(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    crate::remote::windows_acl::restrict_to_current_user(path)?;
    Ok(())
}

fn restrict_private_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    crate::remote::windows_acl::restrict_to_current_user(path)?;
    Ok(())
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = File::options();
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
    let mut output = create_private_file(destination).map_err(|error| {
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

pub(crate) struct OwnedDirectory {
    pub(crate) path: PathBuf,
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
        #[cfg(windows)]
        if let Err(error) = crate::remote::windows_acl::restrict_to_current_user(&path) {
            let _ = fs::remove_dir_all(&path);
            return Err(error);
        }
        Ok(Self {
            path,
            published: false,
        })
    }

    pub(crate) fn staging_for(destination: &Path) -> io::Result<Self> {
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
        sync_directory(&target.path)?;
        if let Some(parent) = target
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            sync_directory(parent)?;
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
