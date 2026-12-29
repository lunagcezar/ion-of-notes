//! Local device identity storage for E2EE (spec 605).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::collab::{ExportFile, Member, export_tree};
use crate::credential_store::{CredentialStore, write_private_file};
use crate::model::{
    CryptoError, DeviceIdentity, EncryptedAttachment, EncryptedBlob, EncryptedE2eePage, SyncHead,
    Workspace, decrypt_workspace_pages,
};

const DEVICE_KEY_PREFIX: &str = "ion-e2ee-device";

/// Stable credential-store key for one workspace/member/device identity.
pub fn device_credential_key(workspace_id: &str, member_id: &str, device_id: &str) -> String {
    format!("{DEVICE_KEY_PREFIX}:{workspace_id}:{member_id}:{device_id}")
}

/// Persist the private device identity through the OS credential store/fallback.
pub fn store_device_identity(
    store: &dyn CredentialStore,
    identity: &DeviceIdentity,
) -> io::Result<()> {
    let key = device_credential_key(
        &identity.workspace_id,
        &identity.member_id,
        &identity.device_id,
    );
    let payload = serde_json::to_string(identity)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    store.set(&key, &payload)
}

/// Load a device identity if it is stored locally.
pub fn load_device_identity(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
) -> io::Result<Option<DeviceIdentity>> {
    let key = device_credential_key(workspace_id, member_id, device_id);
    let Some(payload) = store.get(&key)? else {
        return Ok(None);
    };
    serde_json::from_str(&payload)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Remove a locally stored device identity.
pub fn delete_device_identity(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
) -> io::Result<()> {
    store.delete(&device_credential_key(workspace_id, member_id, device_id))
}

/// One page ciphertext cached locally for an E2EE workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredEncryptedPage {
    pub workspace_id: String,
    pub page_id: String,
    pub revision: u64,
    pub blob: EncryptedBlob,
}

/// Local encrypted page cache: only ciphertext JSON files are persisted.
#[derive(Debug, Clone)]
pub struct EncryptedLocalStore {
    root: PathBuf,
}

impl EncryptedLocalStore {
    /// Create/open a private local cache directory (0700).
    pub fn new(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(root.join("pages"))?;
        fs::create_dir_all(root.join("attachments"))?;
        fs::create_dir_all(root.join("sync"))?;
        fs::create_dir_all(root.join("history"))?;
        restrict_private_directory(&root)?;
        restrict_private_directory(&root.join("pages"))?;
        restrict_private_directory(&root.join("attachments"))?;
        restrict_private_directory(&root.join("sync"))?;
        restrict_private_directory(&root.join("history"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn page_path(&self, page_id: &str) -> io::Result<PathBuf> {
        if page_id.is_empty()
            || page_id.len() > 128
            || !page_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid encrypted page id",
            ));
        }
        Ok(self.root.join("pages").join(format!("{page_id}.json")))
    }

    /// Persist one encrypted page atomically with private permissions.
    pub fn save_page(
        &self,
        workspace_id: &str,
        page_id: &str,
        revision: u64,
        blob: &EncryptedBlob,
    ) -> io::Result<StoredEncryptedPage> {
        blob.validate_structure()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let stored = StoredEncryptedPage {
            workspace_id: workspace_id.to_string(),
            page_id: page_id.to_string(),
            revision,
            blob: blob.clone(),
        };
        let text = serde_json::to_string(&stored)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_private_file(&self.page_path(page_id)?, &text)?;
        Ok(stored)
    }

    /// Load one locally cached encrypted page if present.
    pub fn load_page(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<StoredEncryptedPage>> {
        let path = self.page_path(page_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let stored: StoredEncryptedPage = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if stored.workspace_id != workspace_id || stored.page_id != page_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "local encrypted page belongs to a different workspace/page",
            ));
        }
        Ok(Some(stored))
    }

    /// Remove one cached page (missing files are ignored).
    pub fn delete_page(&self, workspace_id: &str, page_id: &str) -> io::Result<()> {
        let path = self.page_path(page_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let stored: StoredEncryptedPage = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if stored.workspace_id != workspace_id || stored.page_id != page_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "local encrypted page belongs to a different workspace/page",
            ));
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// One encrypted attachment cached locally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredEncryptedAttachment {
    pub workspace_id: String,
    pub attachment_id: String,
    pub revision: u64,
    pub encrypted: EncryptedAttachment,
}

impl EncryptedLocalStore {
    fn attachment_path(&self, attachment_id: &str) -> io::Result<PathBuf> {
        validate_local_id(attachment_id, "attachment")?;
        Ok(self
            .root
            .join("attachments")
            .join(format!("{attachment_id}.json")))
    }

    /// Persist one encrypted attachment package in the private local cache.
    pub fn save_attachment(
        &self,
        workspace_id: &str,
        attachment_id: &str,
        revision: u64,
        encrypted: &EncryptedAttachment,
    ) -> io::Result<StoredEncryptedAttachment> {
        encrypted
            .validate_structure()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let stored = StoredEncryptedAttachment {
            workspace_id: workspace_id.to_string(),
            attachment_id: attachment_id.to_string(),
            revision,
            encrypted: encrypted.clone(),
        };
        let text = serde_json::to_string(&stored)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_private_file(&self.attachment_path(attachment_id)?, &text)?;
        Ok(stored)
    }

    pub fn load_attachment(
        &self,
        workspace_id: &str,
        attachment_id: &str,
    ) -> io::Result<Option<StoredEncryptedAttachment>> {
        let path = self.attachment_path(attachment_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let stored: StoredEncryptedAttachment = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if stored.workspace_id != workspace_id || stored.attachment_id != attachment_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "local encrypted attachment belongs to another workspace",
            ));
        }
        Ok(Some(stored))
    }

    pub fn delete_attachment(&self, workspace_id: &str, attachment_id: &str) -> io::Result<()> {
        let path = self.attachment_path(attachment_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let stored: StoredEncryptedAttachment = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if stored.workspace_id != workspace_id || stored.attachment_id != attachment_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "local encrypted attachment belongs to another workspace",
            ));
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl EncryptedLocalStore {
    fn sync_head_path(&self, page_id: &str) -> io::Result<PathBuf> {
        validate_local_id(page_id, "sync page")?;
        Ok(self.root.join("sync").join(format!("{page_id}.json")))
    }

    /// Persist a trusted sync head privately for rollback detection.
    pub fn save_sync_head(&self, head: &SyncHead) -> io::Result<()> {
        validate_local_id(&head.page_id, "sync page")?;
        let text = serde_json::to_string(head)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_private_file(&self.sync_head_path(&head.page_id)?, &text)
    }

    pub fn load_sync_head(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<SyncHead>> {
        let path = self.sync_head_path(page_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let head: SyncHead = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if head.workspace_id != workspace_id || head.page_id != page_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "trusted sync head belongs to another workspace/page",
            ));
        }
        Ok(Some(head))
    }

    pub fn delete_sync_head(&self, workspace_id: &str, page_id: &str) -> io::Result<()> {
        let path = self.sync_head_path(page_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let head: SyncHead = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if head.workspace_id != workspace_id || head.page_id != page_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "trusted sync head belongs to another workspace/page",
            ));
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// Decrypt E2EE page records into an in-memory workspace and build the normal
/// Markdown/CSV export tree on the client.
pub fn export_e2ee_pages(
    workspace_name: &str,
    workspace_key: &str,
    workspace_id: &str,
    pages: &[EncryptedE2eePage],
    members: &[Member],
) -> Result<Vec<ExportFile>, CryptoError> {
    let decrypted = decrypt_workspace_pages(workspace_key, workspace_id, pages)?;
    let mut workspace = Workspace::default();
    workspace.name = workspace_name.to_string();
    workspace.settings.id = workspace_id.to_string();
    workspace.pages = decrypted;
    Ok(export_tree(&workspace, members))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredHistoryVersion {
    workspace_id: String,
    page_id: String,
    version: u64,
    blob: EncryptedBlob,
}

impl EncryptedLocalStore {
    fn history_dir(&self, page_id: &str) -> io::Result<PathBuf> {
        validate_local_id(page_id, "history page")?;
        let path = self.root.join("history").join(page_id);
        fs::create_dir_all(&path)?;
        restrict_private_directory(&path)?;
        Ok(path)
    }

    fn history_path(&self, page_id: &str, version: u64) -> io::Result<PathBuf> {
        Ok(self.history_dir(page_id)?.join(format!("{version}.json")))
    }

    /// Save one encrypted page history version in the private local cache.
    pub fn save_history_version(
        &self,
        workspace_id: &str,
        page_id: &str,
        version: u64,
        blob: &EncryptedBlob,
    ) -> io::Result<()> {
        blob.validate_structure()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        if version == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "history version must be positive",
            ));
        }
        let stored = StoredHistoryVersion {
            workspace_id: workspace_id.to_string(),
            page_id: page_id.to_string(),
            version,
            blob: blob.clone(),
        };
        let text = serde_json::to_string(&stored)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_private_file(&self.history_path(page_id, version)?, &text)
    }

    pub fn load_history_version(
        &self,
        workspace_id: &str,
        page_id: &str,
        version: u64,
    ) -> io::Result<Option<EncryptedBlob>> {
        let path = self.history_path(page_id, version)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let stored: StoredHistoryVersion = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if stored.workspace_id != workspace_id
            || stored.page_id != page_id
            || stored.version != version
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "local encrypted history belongs to another workspace/page/version",
            ));
        }
        Ok(Some(stored.blob))
    }

    pub fn list_history_versions(&self, workspace_id: &str, page_id: &str) -> io::Result<Vec<u64>> {
        let dir = self.history_dir(page_id)?;
        let mut versions = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(stored) = serde_json::from_str::<StoredHistoryVersion>(&text) else {
                continue;
            };
            if stored.workspace_id == workspace_id && stored.page_id == page_id {
                versions.push(stored.version);
            }
        }
        versions.sort_unstable();
        Ok(versions)
    }
}

fn validate_local_id(id: &str, kind: &str) -> io::Result<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid encrypted {kind} id"),
        ));
    }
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
    let _ = path;
    Ok(())
}
