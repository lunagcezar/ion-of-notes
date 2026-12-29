//! Local device identity storage for E2EE (spec 605).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::collab::{ExportFile, Member, export_tree};
use crate::credential_store::{CredentialStore, write_private_file};
use crate::model::{
    CryptoError, DeviceIdentity, EncryptedAttachment, EncryptedBlob, EncryptedE2eePage,
    EncryptedRecoveryInput, SyncHead, Workspace, WorkspaceContentMode, decrypt_recovery_bundle,
    decrypt_workspace_pages, derive_page_key, encrypt_recovery_bundle, generate_content_key,
    generate_recovery_key,
};
use crate::server::RequestTransport;

const DEVICE_KEY_PREFIX: &str = "ion-e2ee-device";
const WORKSPACE_KEY_PREFIX: &str = "ion-e2ee-workspace";
const ACTIVE_DEVICE_PREFIX: &str = "ion-e2ee-active-device";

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

/// Stable credential-store key for the local workspace content key.
pub fn workspace_key_credential_key(workspace_id: &str) -> String {
    format!("{WORKSPACE_KEY_PREFIX}:{workspace_id}")
}

pub fn store_workspace_key(
    store: &dyn CredentialStore,
    workspace_id: &str,
    content_key: &str,
) -> io::Result<()> {
    store.set(&workspace_key_credential_key(workspace_id), content_key)
}

pub fn load_workspace_key(
    store: &dyn CredentialStore,
    workspace_id: &str,
) -> io::Result<Option<String>> {
    store.get(&workspace_key_credential_key(workspace_id))
}

pub fn delete_workspace_key(store: &dyn CredentialStore, workspace_id: &str) -> io::Result<()> {
    store.delete(&workspace_key_credential_key(workspace_id))
}

fn active_device_credential_key(workspace_id: &str, member_id: &str) -> String {
    format!("{ACTIVE_DEVICE_PREFIX}:{workspace_id}:{member_id}")
}

pub fn store_active_device_id(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
) -> io::Result<()> {
    store.set(
        &active_device_credential_key(workspace_id, member_id),
        device_id,
    )
}

pub fn load_active_device_id(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
) -> io::Result<Option<String>> {
    store.get(&active_device_credential_key(workspace_id, member_id))
}

/// Result of initializing a new E2EE desktop workspace.
#[derive(Debug, Clone)]
pub struct E2eeWorkspaceSetup {
    pub recovery_key: String,
    pub content_key: String,
    pub device_id: String,
    pub device_public_key: String,
}

/// Generate the initial encryption material, enroll the desktop device, upload
/// the opaque recovery envelope and persist local key references.
pub fn initialize_e2ee_workspace<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    store: &dyn CredentialStore,
) -> Result<E2eeWorkspaceSetup, String> {
    client
        .set_e2ee_mode_v2(WorkspaceContentMode::E2ee)
        .map_err(|error| error.to_string())?;
    let content_key = generate_content_key().map_err(|error| error.to_string())?;
    let recovery_key = generate_recovery_key().map_err(|error| error.to_string())?;
    let device_id = format!("desktop-{}", uuid::Uuid::new_v4().simple());
    let device = DeviceIdentity::generate(workspace_id, member_id, &device_id, "Desktop")
        .map_err(|error| error.to_string())?;
    store_device_identity(store, &device).map_err(|error| error.to_string())?;
    let enrollment = device
        .enrollment_with_content_key(None, &content_key)
        .map_err(|error| error.to_string())?;
    client
        .enroll_e2ee_device_v2(&enrollment)
        .map_err(|error| error.to_string())?;
    let envelope = encrypt_recovery_bundle(
        &recovery_key,
        workspace_id,
        member_id,
        content_key.as_bytes(),
    )
    .map_err(|error| error.to_string())?;
    client
        .put_e2ee_recovery_v2(&EncryptedRecoveryInput { envelope })
        .map_err(|error| error.to_string())?;
    store_workspace_key(store, workspace_id, &content_key).map_err(|error| error.to_string())?;
    store_active_device_id(store, workspace_id, member_id, &device_id)
        .map_err(|error| error.to_string())?;
    let device_public_key = device
        .signing_public_key()
        .map_err(|error| error.to_string())?;
    Ok(E2eeWorkspaceSetup {
        recovery_key,
        content_key,
        device_id,
        device_public_key,
    })
}

/// Result of unlocking an E2EE desktop workspace.
#[derive(Debug, Clone)]
pub struct E2eeUnlockedWorkspace {
    pub content_key: String,
    pub device_id: Option<String>,
}

/// Unlock from the sealed content-key envelope of this trusted local device.
/// No recovery key is involved; recovery remains the explicit fallback.
pub fn unlock_e2ee_workspace_with_device<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    store: &dyn CredentialStore,
) -> Result<E2eeUnlockedWorkspace, String> {
    let device_id = load_active_device_id(store, workspace_id, member_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| {
            "No trusted device is available on this device. Use the recovery key.".to_string()
        })?;
    let identity = load_device_identity(store, workspace_id, member_id, &device_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| {
            "This device identity is not available. Use the recovery key.".to_string()
        })?;
    let devices = client
        .list_e2ee_devices_v2()
        .map_err(|error| error.to_string())?;
    let record = devices
        .into_iter()
        .find(|device| {
            device.workspace_id == workspace_id
                && device.member_id == member_id
                && device.device_id == device_id
        })
        .ok_or_else(|| {
            "This device is not enrolled for the workspace. Use the recovery key.".to_string()
        })?;
    if record.revoked_at.is_some() {
        return Err("This device is no longer trusted. Use the recovery key.".to_string());
    }
    let envelope = record
        .key_envelope
        .as_ref()
        .ok_or_else(|| "This device has no key envelope. Use the recovery key.".to_string())?;
    let content_key = identity.open_content_key(envelope).map_err(|_| {
        "This trusted device could not unlock the workspace. Use the recovery key.".to_string()
    })?;
    store_workspace_key(store, workspace_id, &content_key).map_err(|error| error.to_string())?;
    Ok(E2eeUnlockedWorkspace {
        content_key,
        device_id: Some(device_id),
    })
}

/// Decrypt the server's opaque recovery envelope with the user's recovery key
/// and remember the content key in the credential store for this device.
pub fn unlock_e2ee_workspace<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    recovery_key: &str,
    store: &dyn CredentialStore,
) -> Result<E2eeUnlockedWorkspace, String> {
    let recovery_key = recovery_key.trim();
    if recovery_key.is_empty() {
        return Err("Enter the recovery key.".to_string());
    }
    let record = client
        .get_e2ee_recovery_v2()
        .map_err(|error| error.to_string())?;
    let bytes = decrypt_recovery_bundle(recovery_key, &record.envelope, workspace_id, member_id)
        .map_err(|_| "The recovery key does not unlock this workspace.".to_string())?;
    let content_key = String::from_utf8(bytes)
        .map_err(|_| "The recovery envelope does not contain a valid key.".to_string())?;
    derive_page_key(&content_key, workspace_id, "__validation__")
        .map_err(|_| "The recovery envelope does not contain a valid key.".to_string())?;
    store_workspace_key(store, workspace_id, &content_key).map_err(|error| error.to_string())?;
    let device_id =
        load_active_device_id(store, workspace_id, member_id).map_err(|error| error.to_string())?;
    Ok(E2eeUnlockedWorkspace {
        content_key,
        device_id,
    })
}

/// Forget the local workspace key (explicit lock).
pub fn lock_e2ee_workspace(store: &dyn CredentialStore, workspace_id: &str) -> io::Result<()> {
    delete_workspace_key(store, workspace_id)
}
