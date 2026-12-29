//! Cross-process coordination between upload storage and backup jobs
//! (spec 600).

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub(crate) const LOCK_FILE_NAME: &str = ".ion-backup.lock";

/// Resolve the lock file shared by the server and backup jobs.
pub(crate) fn lock_path_for_uploads(uploads: &Path) -> PathBuf {
    if let Some(value) = std::env::var_os("ION_OF_NOTES_BACKUP_LOCK_FILE")
        && !value.is_empty()
    {
        return PathBuf::from(value);
    }
    uploads
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(LOCK_FILE_NAME)
}

/// Held shared by backups and exclusively by physical upload deletion.
pub(crate) struct StorageLock {
    _file: File,
}

impl StorageLock {
    pub(crate) fn shared(path: &Path) -> io::Result<Self> {
        Self::acquire(path, false)
    }

    pub(crate) fn exclusive(path: &Path) -> io::Result<Self> {
        Self::acquire(path, true)
    }

    fn acquire(path: &Path, exclusive: bool) -> io::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        if exclusive {
            file.lock()?;
        } else {
            file.lock_shared()?;
        }
        Ok(Self { _file: file })
    }
}
