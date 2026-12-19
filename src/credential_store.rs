//! Credential store port for remembered remote session tokens (spec-362).
//!
//! The default remembers tokens in the operating system credential store when
//! available (Windows Credential Manager on Windows); otherwise it uses a
//! private file with the same 0600/owner-DACL protections as the session file.

use std::io;
use std::path::PathBuf;

/// Minimal secret storage port keyed by server + account.
pub trait CredentialStore: Send + Sync {
    fn set(&self, key: &str, secret: &str) -> io::Result<()>;
    fn get(&self, key: &str) -> io::Result<Option<String>>;
    fn delete(&self, key: &str) -> io::Result<()>;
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
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string(map)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&self.path)?;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            file.write_all(text.as_bytes())?;
        }
        #[cfg(not(unix))]
        {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&self.path)?;
            crate::remote::windows_acl::restrict_to_current_user(&self.path)?;
            file.write_all(text.as_bytes())?;
        }
        Ok(())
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
        let mut map = self.read_map()?;
        map.remove(key);
        self.write_map(&map)
    }
}

/// System credential store: Windows Credential Manager when compiled for
/// Windows, otherwise the private-file fallback.
#[derive(Debug, Default, Clone)]
pub struct SystemCredentialStore;

impl SystemCredentialStore {
    pub fn new() -> Self {
        Self
    }

    #[cfg(not(windows))]
    fn fallback_path() -> PathBuf {
        crate::remote::session_path().with_extension("cred")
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

impl CredentialStore for SystemCredentialStore {
    fn set(&self, key: &str, secret: &str) -> io::Result<()> {
        #[cfg(windows)]
        {
            windows_store::set(key, secret)
        }
        #[cfg(not(windows))]
        {
            FileCredentialStore::new(Self::fallback_path()).set(key, secret)
        }
    }

    fn get(&self, key: &str) -> io::Result<Option<String>> {
        #[cfg(windows)]
        {
            windows_store::get(key)
        }
        #[cfg(not(windows))]
        {
            FileCredentialStore::new(Self::fallback_path()).get(key)
        }
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        #[cfg(windows)]
        {
            windows_store::delete(key)
        }
        #[cfg(not(windows))]
        {
            FileCredentialStore::new(Self::fallback_path()).delete(key)
        }
    }
}
