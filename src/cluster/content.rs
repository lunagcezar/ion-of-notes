//! Shared content storage port for uploads and video bodies (spec-403).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub trait ContentStore: Send + Sync {
    fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> io::Result<()>;
    fn get(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<Vec<u8>>>;
    fn len(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<u64>>;
    fn delete(&self, workspace_id: &str, upload_id: &str) -> io::Result<()>;
    fn list(&self, workspace_id: &str) -> io::Result<Vec<String>>;

    /// Readiness probe for a shared content backend.
    fn health(&self) -> io::Result<()> {
        Ok(())
    }

    /// Read at most `len` bytes starting at `offset` without materializing the
    /// complete object in adapters that can seek or slice (spec 465).
    fn read_range(
        &self,
        workspace_id: &str,
        upload_id: &str,
        offset: u64,
        len: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        let Some(bytes) = self.get(workspace_id, upload_id)? else {
            return Ok(None);
        };
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let end = start.saturating_add(len).min(bytes.len());
        Ok(Some(bytes[start..end].to_vec()))
    }
}

type ObjectMap = BTreeMap<(String, String), Vec<u8>>;

#[derive(Clone, Default)]
pub struct InMemoryContentStore {
    objects: Arc<Mutex<ObjectMap>>,
}

impl ContentStore for InMemoryContentStore {
    fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> io::Result<()> {
        validate_id(upload_id)?;
        self.objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?
            .insert(
                (workspace_id.to_string(), upload_id.to_string()),
                bytes.to_vec(),
            );
        Ok(())
    }

    fn get(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<Vec<u8>>> {
        validate_id(upload_id)?;
        Ok(self
            .objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?
            .get(&(workspace_id.to_string(), upload_id.to_string()))
            .cloned())
    }

    fn len(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<u64>> {
        validate_id(upload_id)?;
        Ok(self
            .objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?
            .get(&(workspace_id.to_string(), upload_id.to_string()))
            .map(|bytes| bytes.len() as u64))
    }

    fn delete(&self, workspace_id: &str, upload_id: &str) -> io::Result<()> {
        validate_id(upload_id)?;
        self.objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?
            .remove(&(workspace_id.to_string(), upload_id.to_string()));
        Ok(())
    }

    fn list(&self, workspace_id: &str) -> io::Result<Vec<String>> {
        Ok(self
            .objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?
            .keys()
            .filter(|(workspace, _)| workspace == workspace_id)
            .map(|(_, id)| id.clone())
            .collect())
    }

    fn read_range(
        &self,
        workspace_id: &str,
        upload_id: &str,
        offset: u64,
        len: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        validate_id(upload_id)?;
        let objects = self
            .objects
            .lock()
            .map_err(|_| io::Error::other("content store poisoned"))?;
        let Some(bytes) = objects.get(&(workspace_id.to_string(), upload_id.to_string())) else {
            return Ok(None);
        };
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let end = start.saturating_add(len).min(bytes.len());
        Ok(Some(bytes[start..end].to_vec()))
    }
}

/// Filesystem content store scoped under a root directory.
#[derive(Debug, Clone)]
pub struct LocalContentStore {
    root: PathBuf,
}

impl LocalContentStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn workspace_dir(&self, workspace_id: &str) -> io::Result<PathBuf> {
        validate_workspace_id(workspace_id)?;
        Ok(self.root.join(workspace_id))
    }
}

impl ContentStore for LocalContentStore {
    fn health(&self) -> io::Result<()> {
        crate::store::validate_writable_directory(&self.root)
    }

    fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> io::Result<()> {
        validate_id(upload_id)?;
        let dir = self.workspace_dir(workspace_id)?;
        fs::create_dir_all(&dir)?;
        let target = dir.join(upload_id);
        let temporary = dir.join(format!("{upload_id}.tmp"));
        fs::write(&temporary, bytes)?;
        if fs::rename(&temporary, &target).is_err() {
            let _ = fs::remove_file(&target);
            fs::rename(&temporary, &target)?;
        }
        Ok(())
    }

    fn get(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<Vec<u8>>> {
        validate_id(upload_id)?;
        let path = self.workspace_dir(workspace_id)?.join(upload_id);
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn len(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<u64>> {
        validate_id(upload_id)?;
        let path = self.workspace_dir(workspace_id)?.join(upload_id);
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => Ok(Some(metadata.len())),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn delete(&self, workspace_id: &str, upload_id: &str) -> io::Result<()> {
        validate_id(upload_id)?;
        let path = self.workspace_dir(workspace_id)?.join(upload_id);
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn list(&self, workspace_id: &str) -> io::Result<Vec<String>> {
        let dir = self.workspace_dir(workspace_id)?;
        match fs::read_dir(dir) {
            Ok(entries) => {
                let mut names = Vec::new();
                for entry in entries {
                    let entry = entry?;
                    if entry.file_type()?.is_file() {
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                }
                names.sort();
                Ok(names)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    fn read_range(
        &self,
        workspace_id: &str,
        upload_id: &str,
        offset: u64,
        len: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        use std::io::{Read as _, Seek as _, SeekFrom};

        validate_id(upload_id)?;
        let path = self.workspace_dir(workspace_id)?.join(upload_id);
        let mut file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::with_capacity(len.min(1024 * 1024));
        file.take(len as u64).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }
}

pub(crate) fn validate_id(id: &str) -> io::Result<()> {
    if id.is_empty() || id.contains(['/', '\\', '\0']) || id.contains("..") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid upload content id",
        ));
    }
    Ok(())
}

pub(crate) fn validate_workspace_id(id: &str) -> io::Result<()> {
    if id.is_empty() || id.contains(['/', '\\', '\0']) || id.contains("..") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid workspace content scope",
        ));
    }
    Ok(())
}
