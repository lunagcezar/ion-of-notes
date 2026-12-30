//! Release preflight and SQLite backup/restore helpers (spec-367).

use crate::email::EmailEnv;
use crate::model::UploadStatus;
use crate::store::sqlite::verify_backup;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

mod backup_drill;
mod error;
mod storage_lock;
mod workspace_bundle;
pub use backup_drill::{ResticDrillConfig, RestoreDrillReport, run_restic_restore_drill};
pub use error::{OperationKind, OpsError, OpsErrorKind, OpsPhase};
pub(crate) use storage_lock::{StorageLock, lock_path_for_uploads};
pub(crate) use workspace_bundle::OwnedDirectory;
pub use workspace_bundle::{backup_workspace, restore_workspace};

use OpsErrorKind::{
    ExistingTarget, IntegrityMismatch, InvalidDatabase, InvalidInput, MissingSource,
    PersistenceFailed, PublicationFailed, StagingFailed, UnsupportedSchema,
};

/// Flush a directory entry so a rename/creation is durable on Unix.
pub(crate) fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::File::open(path)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

/// Validate an operator configuration before starting a production server.
///
/// Errors name settings, never secret values.
pub fn preflight_config(vars: &BTreeMap<String, String>) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let get = |key: &str| vars.get(key).map(|value| value.trim());
    let allow_default = matches!(
        get("ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD"),
        Some("1" | "true")
    );
    let password = get("ION_OF_NOTES_OWNER_PASSWORD").filter(|value| !value.is_empty());
    let password_file = get("ION_OF_NOTES_OWNER_PASSWORD_FILE").filter(|value| !value.is_empty());
    if password.is_none() && password_file.is_none() && !allow_default {
        errors.push(
            "set ION_OF_NOTES_OWNER_PASSWORD or ION_OF_NOTES_OWNER_PASSWORD_FILE".to_string(),
        );
    }
    if allow_default {
        errors.push("ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD is development-only".to_string());
    }
    if let Some(path) = password_file {
        match std::fs::read_to_string(path) {
            Ok(text) if !text.trim().is_empty() => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if std::fs::metadata(path)
                        .map(|metadata| metadata.permissions().mode() & 0o077 != 0)
                        .unwrap_or(true)
                    {
                        errors.push(
                            "owner password file must not be group/world accessible (chmod 600)"
                                .to_string(),
                        );
                    }
                }
            }
            Ok(_) => errors.push("owner password file is empty".to_string()),
            Err(_) => errors.push("owner password file is not readable".to_string()),
        }
    }
    match get("ION_OF_NOTES_PUBLIC_URL").filter(|value| !value.is_empty()) {
        Some(url) => {
            if !url.starts_with("https://")
                && !url.starts_with("http://127.0.0.1")
                && !url.starts_with("http://localhost")
            {
                errors
                    .push("ION_OF_NOTES_PUBLIC_URL must use https:// outside loopback".to_string());
            }
        }
        None => errors.push("ION_OF_NOTES_PUBLIC_URL is required for actionable links".to_string()),
    }
    if get("ION_OF_NOTES_EMAIL_PROVIDER").is_some_and(|value| !value.is_empty()) {
        let pairs = vars.iter().map(|(k, v)| (k.clone(), v.clone()));
        if let Err(error) = crate::email::parse_email_config(&EmailEnv::from_pairs(pairs)) {
            errors.push(format!("email configuration: {error}"));
        }
    }
    if let Some(trusted) = get("ION_OF_NOTES_TRUSTED_PROXIES").filter(|value| !value.is_empty()) {
        for entry in trusted.split(',') {
            if entry.trim().parse::<std::net::IpAddr>().is_err() {
                errors
                    .push("ION_OF_NOTES_TRUSTED_PROXIES entries must be IP addresses".to_string());
                break;
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Create a consistent SQLite backup with `VACUUM INTO`; refuses to overwrite.
pub fn backup_sqlite(source: &Path, backup: &Path) -> Result<(), OpsError> {
    if backup.exists() {
        return Err(OpsError::new(
            OperationKind::Backup,
            OpsPhase::DestinationCheck,
            ExistingTarget,
            io::ErrorKind::AlreadyExists,
            "backup destination already exists",
        ));
    }
    if !source.exists() {
        return Err(OpsError::new(
            OperationKind::Backup,
            OpsPhase::SourceCheck,
            MissingSource,
            io::ErrorKind::NotFound,
            "source database not found",
        ));
    }
    if let Some(parent) = backup.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            OpsError::from_io(
                OperationKind::Backup,
                OpsPhase::Staging,
                StagingFailed,
                "create backup directory",
                error,
            )
        })?;
    }
    let connection =
        rusqlite::Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| {
            OpsError::new(
                OperationKind::Backup,
                OpsPhase::SourceCheck,
                InvalidDatabase,
                io::ErrorKind::InvalidData,
                format!("open source database: {error}"),
            )
        })?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|error| {
            OpsError::new(
                OperationKind::Backup,
                OpsPhase::Snapshot,
                PersistenceFailed,
                io::ErrorKind::Other,
                format!("configure backup connection: {error}"),
            )
        })?;
    let backup_path = backup.to_str().ok_or_else(|| {
        OpsError::new(
            OperationKind::Backup,
            OpsPhase::DestinationCheck,
            InvalidInput,
            io::ErrorKind::InvalidInput,
            "backup path is not UTF-8",
        )
    })?;
    connection
        .execute("VACUUM INTO ?1", rusqlite::params![backup_path])
        .map_err(|error| {
            OpsError::new(
                OperationKind::Backup,
                OpsPhase::Snapshot,
                PersistenceFailed,
                io::ErrorKind::Other,
                format!("VACUUM INTO failed: {error}"),
            )
        })?;
    Ok(())
}

fn verify_database_only_backup(path: &Path) -> Result<(), OpsError> {
    let snapshot = verify_backup_inner(path, OperationKind::Restore, OpsPhase::Verification)?;
    if snapshot
        .uploads
        .iter()
        .any(|upload| upload.status == UploadStatus::Uploaded)
    {
        return Err(OpsError::new(
            OperationKind::Restore,
            OpsPhase::Verification,
            IntegrityMismatch,
            io::ErrorKind::InvalidData,
            "the database references external uploads. Restore a complete backup with --restore-workspace",
        ));
    }
    Ok(())
}

/// Restore a verified SQLite backup to a new/fresh database path.
pub fn restore_sqlite(backup: &Path, target: &Path) -> Result<(), OpsError> {
    let metadata = backup.metadata().map_err(|error| {
        let kind = if error.kind() == io::ErrorKind::NotFound {
            MissingSource
        } else {
            InvalidInput
        };
        let phase = OpsPhase::SourceCheck;
        OpsError::from_io(
            OperationKind::Restore,
            phase,
            kind,
            "read backup metadata",
            error,
        )
    })?;
    if !metadata.is_file() {
        return Err(OpsError::new(
            OperationKind::Restore,
            OpsPhase::SourceCheck,
            InvalidDatabase,
            io::ErrorKind::InvalidData,
            "backup must be a regular file",
        ));
    }
    require_standalone_backup(backup)?;
    if target.exists() {
        return Err(OpsError::new(
            OperationKind::Restore,
            OpsPhase::DestinationCheck,
            ExistingTarget,
            io::ErrorKind::AlreadyExists,
            "restore target already exists; use a fresh path",
        ));
    }
    let stage = OwnedDirectory::staging_for(target).map_err(|error| {
        OpsError::from_io(
            OperationKind::Restore,
            OpsPhase::Staging,
            StagingFailed,
            "create restore staging directory",
            error,
        )
    })?;
    let staged = stage.path.join("database.sqlite3");
    {
        let copy = || -> io::Result<()> {
            let mut source = std::fs::File::open(backup)?;
            let mut copy = std::fs::File::create_new(&staged)?;
            io::copy(&mut source, &mut copy)?;
            copy.sync_all()?;
            Ok(())
        };
        copy().map_err(|error| {
            OpsError::from_io(
                OperationKind::Restore,
                OpsPhase::Staging,
                StagingFailed,
                "copy backup into staging",
                error,
            )
        })?;
    }
    require_standalone_backup(backup)?;
    verify_database_only_backup(&staged)?;
    // Both paths are on the same filesystem. A hard link publishes the complete
    // verified file atomically and fails if another operation claimed the target.
    std::fs::hard_link(&staged, target).map_err(|error| {
        OpsError::from_io(
            OperationKind::Restore,
            OpsPhase::Publication,
            PublicationFailed,
            "publish restored database",
            error,
        )
    })
}

fn require_standalone_backup(backup: &Path) -> Result<(), OpsError> {
    for suffix in ["-wal", "-journal"] {
        let mut sidecar = backup.as_os_str().to_os_string();
        sidecar.push(suffix);
        match std::fs::symlink_metadata(sidecar) {
            Ok(metadata) if !metadata.is_file() || metadata.len() > 0 => {
                return Err(OpsError::new(
                    OperationKind::Restore,
                    OpsPhase::SourceCheck,
                    InvalidDatabase,
                    io::ErrorKind::InvalidData,
                    "source depends on a SQLite journal. Create a standalone backup with --backup or --backup-workspace",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(OpsError::from_io(
                    OperationKind::Restore,
                    OpsPhase::SourceCheck,
                    InvalidInput,
                    "inspect SQLite journal sidecar",
                    error,
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn verify_backup_inner(
    path: &Path,
    operation: OperationKind,
    phase: OpsPhase,
) -> Result<crate::store::sqlite::BackupSnapshot, OpsError> {
    verify_backup(path).map_err(|error| {
        let message = error.to_string();
        let kind = if message.contains("unsupported application schema") {
            UnsupportedSchema
        } else {
            InvalidDatabase
        };
        OpsError::from_io(operation, phase, kind, "verify database backup", error)
    })
}
