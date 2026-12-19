//! Offline single-node SQLite backups with their externally stored uploads.

use super::{backup_sqlite, verify_sqlite};
use crate::model::{UploadStatus, now_iso};
use crate::store::sqlite::{BackupSnapshot, backup_snapshot};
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
pub fn backup_workspace(database: &Path, uploads: &Path, destination: &Path) -> io::Result<()> {
    let stage = OwnedDirectory::staging_for(destination)?;
    let staged_database = stage.path.join(DATABASE);
    backup_sqlite(database, &staged_database)?;
    File::options()
        .write(true)
        .open(&staged_database)?
        .sync_all()?;
    let snapshot = backup_snapshot(&staged_database)?;
    let staged_uploads = stage.path.join(UPLOADS);
    fs::create_dir(&staged_uploads)?;
    let mut upload_integrity = BTreeMap::new();
    for (id, declared_size) in required_uploads(&snapshot)? {
        let integrity = copy_file(&uploads.join(id), &staged_uploads.join(id))?;
        if declared_size.is_some_and(|size| size != integrity.bytes) {
            return Err(invalid_data(format!(
                "stored size does not match upload {id}"
            )));
        }
        upload_integrity.insert(id.to_owned(), integrity);
    }
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        schema_version: snapshot.schema_version,
        workspace_revision: snapshot.workspace_revision,
        created_at: now_iso(),
        database: integrity(&staged_database)?,
        uploads: upload_integrity,
    };
    let file = File::create_new(stage.path.join(MANIFEST))?;
    serde_json::to_writer_pretty(&file, &manifest).map_err(io::Error::other)?;
    file.sync_all()?;
    stage.publish(destination, &[DATABASE, UPLOADS, MANIFEST])
}

/// Verify a workspace bundle and restore it to a fresh server data directory.
pub fn restore_workspace(bundle: &Path, destination: &Path) -> io::Result<()> {
    let manifest: Manifest = serde_json::from_reader(open_regular(&bundle.join(MANIFEST))?)
        .map_err(|error| invalid_data(format!("invalid workspace bundle manifest: {error}")))?;
    if manifest.format_version != FORMAT_VERSION {
        return Err(invalid_data(format!(
            "unsupported workspace bundle format {} (supported: {FORMAT_VERSION})",
            manifest.format_version
        )));
    }
    let stage = OwnedDirectory::staging_for(destination)?;
    let staged_database = stage.path.join(DATABASE);
    if copy_file(&bundle.join(DATABASE), &staged_database)? != manifest.database {
        return Err(invalid_data(
            "database integrity does not match the manifest",
        ));
    }
    verify_sqlite(&staged_database)?;
    let snapshot = backup_snapshot(&staged_database)?;
    if snapshot.schema_version != manifest.schema_version
        || snapshot.workspace_revision != manifest.workspace_revision
    {
        return Err(invalid_data(
            "database snapshot does not match the manifest",
        ));
    }
    let expected = required_uploads(&snapshot)?;
    if expected.len() != manifest.uploads.len() {
        return Err(invalid_data("upload inventory does not match the manifest"));
    }
    let bundle_uploads = bundle.join(UPLOADS);
    if !fs::symlink_metadata(&bundle_uploads)?.is_dir() {
        return Err(invalid_data("bundle uploads must be a directory"));
    }
    let staged_uploads = stage.path.join(UPLOADS);
    fs::create_dir(&staged_uploads)?;
    for (id, declared_size) in expected {
        let entry = manifest
            .uploads
            .get(id)
            .ok_or_else(|| invalid_data(format!("upload {id} missing from manifest")))?;
        let actual = copy_file(&bundle_uploads.join(id), &staged_uploads.join(id))?;
        if actual != *entry || declared_size.is_some_and(|size| size != actual.bytes) {
            return Err(invalid_data(format!("upload {id} integrity check failed")));
        }
    }
    stage.publish(destination, &[UPLOADS, DATABASE])
}

fn required_uploads(snapshot: &BackupSnapshot) -> io::Result<BTreeMap<&str, Option<u64>>> {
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
            return Err(invalid_data(
                "invalid or duplicate ID for a completed upload",
            ));
        }
    }
    Ok(required)
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn open_regular(path: &Path) -> io::Result<File> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        io::Error::new(error.kind(), format!("read {}: {error}", path.display()))
    })?;
    if !metadata.is_file() {
        return Err(invalid_data(format!(
            "expected regular file at {}",
            path.display()
        )));
    }
    File::open(path)
}

fn integrity(path: &Path) -> io::Result<FileIntegrity> {
    let mut digest = Sha256::new();
    let bytes = io::copy(&mut open_regular(path)?, &mut digest)?;
    Ok(FileIntegrity {
        bytes,
        sha256: format!("{:x}", digest.finalize()),
    })
}

fn copy_file(source: &Path, destination: &Path) -> io::Result<FileIntegrity> {
    let mut input = open_regular(source)?;
    let mut output = File::create_new(destination)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    integrity(destination)
}

struct OwnedDirectory {
    path: PathBuf,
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

    fn staging_for(destination: &Path) -> io::Result<Self> {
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
