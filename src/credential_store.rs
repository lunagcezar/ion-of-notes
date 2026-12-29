//! Credential store port for remembered remote session tokens (spec-362).
//!
//! The default remembers tokens in the operating system credential store when
//! available (Windows Credential Manager, macOS Keychain, Linux/BSD Secret
//! Service); otherwise it uses a private file with the same 0600/owner-DACL
//! protections as the session file.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Publish a fully written private file without truncating the previous version.
///
/// The staging file uses `create_new` with private permissions, is synced
/// before the rename and is removed on failure. Crash-left staging files are
/// swept by [`sweep_credential_temps`].
pub(crate) fn write_private_file(path: &Path, text: &str) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".ion-credential-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let write = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        #[cfg(windows)]
        crate::remote::windows_acl::restrict_to_current_user(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    })();
    drop(file);
    let result = write.and_then(|()| fs::rename(&temporary, path));
    if result.is_err()
        && let Err(error) = fs::remove_file(&temporary)
    {
        tracing::warn!(kind = ?error.kind(), "private credential staging cleanup failed");
    }
    result
}

/// Remove crash-left private staging files (`.ion-credential-*.tmp`) in one
/// directory without following symlinks or touching unrelated entries.
pub fn sweep_credential_temps(directory: &Path) -> io::Result<usize> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut removed = 0;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "credential temporary sweep read failed");
                continue;
            }
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(".ion-credential-") || !name.ends_with(".tmp") {
            continue;
        }
        let metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "credential temporary sweep metadata failed");
                continue;
            }
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "credential temporary sweep removal failed");
            }
        }
    }
    Ok(removed)
}

/// Where a credential write actually stored its secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialFallback {
    /// The native platform store was not reachable; the hardened private file
    /// was used instead.
    Unavailable { path: PathBuf },
    /// The native platform store was explicitly disabled by the user.
    Disabled { path: PathBuf },
}

impl CredentialFallback {
    /// Location of the private fallback file (never the secret itself).
    pub fn path(&self) -> &Path {
        match self {
            Self::Unavailable { path } | Self::Disabled { path } => path,
        }
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled { .. })
    }
}

/// Result of one credential write, distinguishing the native backend from an
/// explicit or availability-driven fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialWriteOutcome {
    Native,
    Fallback(CredentialFallback),
}

/// Minimal secret storage port keyed by server + account.
pub trait CredentialStore: Send + Sync {
    fn set(&self, key: &str, secret: &str) -> io::Result<()>;
    fn get(&self, key: &str) -> io::Result<Option<String>>;
    fn delete(&self, key: &str) -> io::Result<()>;

    /// Store already-encrypted material that can exceed native secret size limits.
    fn set_private_blob(&self, key: &str, blob: &str) -> io::Result<()> {
        self.set(key, blob)
    }

    fn get_private_blob(&self, key: &str) -> io::Result<Option<String>> {
        self.get(key)
    }

    fn delete_private_blob(&self, key: &str) -> io::Result<()> {
        self.delete(key)
    }

    /// Report which backend accepted the secret. Custom stores are native by
    /// default; `SystemCredentialStore` reports its private-file fallback.
    fn set_with_outcome(&self, key: &str, secret: &str) -> io::Result<CredentialWriteOutcome> {
        self.set(key, secret)?;
        Ok(CredentialWriteOutcome::Native)
    }
}

/// A deterministic in-memory store for tests and injected desktop flows.
#[derive(Debug, Default)]
pub struct MemoryCredentialStore {
    entries: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
}

impl CredentialStore for MemoryCredentialStore {
    fn set(&self, key: &str, secret: &str) -> io::Result<()> {
        self.entries
            .lock()
            .map_err(|_| io::Error::other("credential store poisoned"))?
            .insert(key.to_string(), secret.to_string());
        Ok(())
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        Ok(self
            .entries
            .lock()
            .map_err(|_| io::Error::other("credential store poisoned"))?
            .get(key)
            .cloned())
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        self.entries
            .lock()
            .map_err(|_| io::Error::other("credential store poisoned"))?
            .remove(key);
        Ok(())
    }
}

/// Private-file fallback used on headless/non-Windows systems without a store.
#[derive(Debug, Clone)]
pub struct FileCredentialStore {
    pub path: PathBuf,
}

impl FileCredentialStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn read_map(&self) -> io::Result<std::collections::BTreeMap<String, String>> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
            Err(error) => Err(error),
        }
    }

    fn write_map(&self, map: &std::collections::BTreeMap<String, String>) -> io::Result<()> {
        let text = serde_json::to_string(map)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_private_file(&self.path, &text)
    }
}

impl CredentialStore for FileCredentialStore {
    fn set(&self, key: &str, secret: &str) -> io::Result<()> {
        let mut map = self.read_map()?;
        map.insert(key.to_string(), secret.to_string());
        self.write_map(&map)
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        Ok(self.read_map()?.get(key).cloned())
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        if !self.path.exists() {
            return Ok(());
        }
        let mut map = self.read_map()?;
        map.remove(key);
        if map.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            };
        }
        self.write_map(&map)
    }
}

/// System credential store: Windows Credential Manager on Windows, Keychain
/// on macOS and Secret Service on other Unix desktops. Falls back to a private
/// file when the platform store is unavailable (headless hosts, locked session,
/// Android until Keystore is wired, or explicit opt-out).
#[derive(Debug, Clone)]
pub struct SystemCredentialStore {
    fallback: PathBuf,
    native_disabled: bool,
}

impl SystemCredentialStore {
    pub fn new() -> Self {
        let store = Self {
            fallback: Self::fallback_path(),
            native_disabled: false,
        };
        store.sweep_stale_temps();
        store
    }

    /// Use a specific fallback path (tests and injected desktop flows).
    pub fn with_fallback(fallback: PathBuf) -> Self {
        let store = Self {
            fallback,
            native_disabled: false,
        };
        store.sweep_stale_temps();
        store
    }

    /// Use a specific fallback path and force the explicit-disable path
    /// without mutating process environment variables (tests).
    pub fn with_fallback_disabled(fallback: PathBuf) -> Self {
        let store = Self {
            fallback,
            native_disabled: true,
        };
        store.sweep_stale_temps();
        store
    }

    /// Remove crash-left temporary credential files beside the fallback path.
    pub fn sweep_stale_temps(&self) -> usize {
        let parent = self
            .fallback
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        match sweep_credential_temps(parent) {
            Ok(count) => count,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "credential temporary sweep failed");
                0
            }
        }
    }

    fn fallback_path() -> PathBuf {
        crate::remote::session_path().with_extension("cred")
    }

    fn fallback_file(&self) -> FileCredentialStore {
        FileCredentialStore::new(self.fallback.clone())
    }

    fn native_disabled(&self) -> bool {
        self.native_disabled
            || std::env::var_os("ION_OF_NOTES_DISABLE_CREDENTIAL_STORE").is_some_and(|value| {
                let value = value.to_string_lossy();
                value == "1" || value.eq_ignore_ascii_case("true")
            })
    }
}

impl Default for SystemCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Outcome of calling the native platform store.
#[allow(dead_code)] // `Unavailable` is not produced on Windows.
enum NativeFailure {
    /// The platform store is not reachable on this host/session: use the
    /// hardened private file instead.
    Unavailable(io::Error),
    /// A real operation failure on a reachable store: surface it.
    Failed(io::Error),
}

#[cfg(windows)]
mod native_store {
    use super::*;

    pub(super) fn set(key: &str, secret: &str) -> Result<(), NativeFailure> {
        windows_store::set(key, secret).map_err(NativeFailure::Failed)
    }

    pub(super) fn get(key: &str) -> Result<Option<String>, NativeFailure> {
        windows_store::get(key).map_err(NativeFailure::Failed)
    }

    pub(super) fn delete(key: &str) -> Result<(), NativeFailure> {
        windows_store::delete(key).map_err(NativeFailure::Failed)
    }
}

#[cfg(all(unix, not(any(target_os = "android", target_os = "ios"))))]
mod native_store {
    use super::*;
    use keyring::{Entry, Error};

    /// Service name under which entries are registered in Keychain / Secret
    /// Service; the user part is a hash of server + account so arbitrary URLs
    /// or e-mails never hit platform attribute limits.
    const SERVICE: &str = "ion-of-notes";

    fn entry(key: &str) -> Result<Entry, Error> {
        Entry::new(
            SERVICE,
            &format!("session-{}", crate::auth::hash_token(key)),
        )
    }

    fn unavailable(error: Error) -> NativeFailure {
        NativeFailure::Unavailable(io::Error::other(error))
    }

    pub(super) fn set(key: &str, secret: &str) -> Result<(), NativeFailure> {
        let entry = entry(key).map_err(unavailable)?;
        entry.set_password(secret).map_err(unavailable)
    }

    pub(super) fn get(key: &str) -> Result<Option<String>, NativeFailure> {
        let entry = entry(key).map_err(unavailable)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(unavailable(error)),
        }
    }

    pub(super) fn delete(key: &str) -> Result<(), NativeFailure> {
        let entry = entry(key).map_err(unavailable)?;
        match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(unavailable(error)),
        }
    }
}

#[cfg(not(any(windows, all(unix, not(any(target_os = "android", target_os = "ios"))))))]
mod native_store {
    use super::*;

    fn unsupported() -> NativeFailure {
        NativeFailure::Unavailable(io::Error::new(
            io::ErrorKind::Unsupported,
            "no system credential store on this target",
        ))
    }

    pub(super) fn set(_key: &str, _secret: &str) -> Result<(), NativeFailure> {
        Err(unsupported())
    }

    pub(super) fn get(_key: &str) -> Result<Option<String>, NativeFailure> {
        Err(unsupported())
    }

    pub(super) fn delete(_key: &str) -> Result<(), NativeFailure> {
        Err(unsupported())
    }
}

#[cfg(windows)]
mod windows_store {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target(key: &str) -> Vec<u16> {
        wide(&format!(
            "ion-of-notes:session:{}",
            crate::auth::hash_token(key)
        ))
    }

    pub(super) fn set(key: &str, secret: &str) -> io::Result<()> {
        let mut target_name = target(key);
        let mut user = wide("ion-of-notes");
        let mut blob = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_name.as_mut_ptr(),
            Comment: ptr::null_mut(),
            LastWritten: Default::default(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: pointers in CREDENTIALW refer to live buffers for this call.
        let ok = unsafe { CredWriteW(&credential, 0) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn get(key: &str) -> io::Result<Option<String>> {
        let target_name = target(key);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: valid target UTF-16 buffer; CredFree frees the returned block.
        let ok = unsafe { CredReadW(target_name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(1168) {
                return Ok(None);
            }
            return Err(error);
        }
        // SAFETY: CredReadW returned a valid CREDENTIALW pointer.
        let value = unsafe {
            let credential_ref = &*credential;
            let bytes = if credential_ref.CredentialBlobSize == 0
                || credential_ref.CredentialBlob.is_null()
            {
                Vec::new()
            } else {
                std::slice::from_raw_parts(
                    credential_ref.CredentialBlob,
                    credential_ref.CredentialBlobSize as usize,
                )
                .to_vec()
            };
            CredFree(credential as *const core::ffi::c_void);
            String::from_utf8(bytes)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid credential"))
        }?;
        Ok(Some(value))
    }

    pub(super) fn delete(key: &str) -> io::Result<()> {
        let target_name = target(key);
        // SAFETY: valid UTF-16 target buffer.
        let ok = unsafe { CredDeleteW(target_name.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(1168) {
                return Ok(());
            }
            return Err(error);
        }
        Ok(())
    }
}

impl SystemCredentialStore {
    fn private_blob_path(&self, key: &str) -> PathBuf {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(key.as_bytes());
        self.fallback.with_extension(format!("{digest:x}.blob"))
    }
}

impl CredentialStore for SystemCredentialStore {
    fn set_private_blob(&self, key: &str, blob: &str) -> io::Result<()> {
        write_private_file(&self.private_blob_path(key), blob)
    }

    fn get_private_blob(&self, key: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.private_blob_path(key)) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.get(key),
            Err(error) => Err(error),
        }
    }

    fn delete_private_blob(&self, key: &str) -> io::Result<()> {
        match fs::remove_file(self.private_blob_path(key)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.delete(key),
            Err(error) => Err(error),
        }
    }

    fn set(&self, key: &str, secret: &str) -> io::Result<()> {
        self.set_with_outcome(key, secret).map(|_| ())
    }

    fn set_with_outcome(&self, key: &str, secret: &str) -> io::Result<CredentialWriteOutcome> {
        if self.native_disabled() {
            self.fallback_file().set(key, secret)?;
            return Ok(CredentialWriteOutcome::Fallback(
                CredentialFallback::Disabled {
                    path: self.fallback.clone(),
                },
            ));
        }
        match native_store::set(key, secret) {
            Ok(()) => Ok(CredentialWriteOutcome::Native),
            Err(NativeFailure::Unavailable(error)) => {
                tracing::debug!(
                    kind = ?error.kind(),
                    "native credential store unavailable; using private fallback"
                );
                self.fallback_file().set(key, secret)?;
                Ok(CredentialWriteOutcome::Fallback(
                    CredentialFallback::Unavailable {
                        path: self.fallback.clone(),
                    },
                ))
            }
            Err(NativeFailure::Failed(error)) => Err(error),
        }
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        if self.native_disabled() {
            return self.fallback_file().get(key);
        }
        match native_store::get(key) {
            Ok(Some(secret)) => Ok(Some(secret)),
            Ok(None) => self.fallback_file().get(key),
            Err(NativeFailure::Unavailable(_)) => self.fallback_file().get(key),
            Err(NativeFailure::Failed(error)) => Err(error),
        }
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        let native = if self.native_disabled() {
            Ok(())
        } else {
            match native_store::delete(key) {
                Ok(()) | Err(NativeFailure::Unavailable(_)) => Ok(()),
                Err(NativeFailure::Failed(error)) => Err(error),
            }
        };
        let fallback = self.fallback_file().delete(key);
        native.and(fallback)
    }
}
