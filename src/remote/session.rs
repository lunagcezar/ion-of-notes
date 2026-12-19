use super::*;

/// A persisted remote login. Only the session token is stored; the password is
/// never written to disk.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSession {
    pub base_url: String,
    pub email: String,
    pub token: String,
}

impl std::fmt::Debug for RemoteSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteSession")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// Default location of the remembered remote session.
pub fn session_path() -> PathBuf {
    crate::store::data_path().with_file_name("remote-session.json")
}

/// Persist a session at an explicit path (tests, alternate profiles).
pub fn save_session_at(path: &Path, session: &RemoteSession) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(session)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_private_file(path, &text)?;
    Ok(())
}

fn write_private_file(path: &Path, text: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        // `mode` only applies when the file is created. Tighten an existing
        // file before writing the token into it.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(text.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        // Create the file before applying the DACL so the token is never
        // written to an unhardened path.
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        super::windows_acl::restrict_to_current_user(path)?;
        file.write_all(text.as_bytes())?;
    }
    Ok(())
}

/// Load a session for `base_url`, ignoring missing/malformed/other-server files.
pub fn load_session_at(path: &Path, base_url: &str) -> Option<RemoteSession> {
    read_session_at(path, base_url).ok().flatten()
}

/// Read a remembered session, distinguishing a missing file from an invalid one.
pub fn read_session_at(path: &Path, base_url: &str) -> io::Result<Option<RemoteSession>> {
    let expected = base_url.trim_end_matches('/');
    Ok(read_saved_session_at(path)?
        .filter(|session| session.base_url.trim_end_matches('/') == expected))
}

pub(crate) fn read_saved_session_at(path: &Path) -> io::Result<Option<RemoteSession>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let session: RemoteSession = serde_json::from_str(&text)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid remembered session"))?;
    Ok(Some(session))
}

/// Remove a saved session. Missing files are fine.
pub fn clear_session_at(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Persist the remembered session in the default profile location.
pub fn save_session(base_url: &str, email: &str, token: &str) -> io::Result<()> {
    save_session_at(
        &session_path(),
        &RemoteSession {
            base_url: base_url.to_string(),
            email: email.to_string(),
            token: token.to_string(),
        },
    )
}

/// Load the remembered session for `base_url`.
pub fn load_session(base_url: &str) -> Option<RemoteSession> {
    load_session_at(&session_path(), base_url)
}

/// Forget the remembered session.
pub fn clear_session() -> io::Result<()> {
    clear_session_at(&session_path())
}

/// Store the token in a credential store and keep only non-secret metadata in
/// the session file (spec-362). Falls back to the hardened private file when
/// the store is unavailable.
pub fn save_session_with_store(
    path: &Path,
    session: &RemoteSession,
    store: &dyn crate::credential_store::CredentialStore,
) -> io::Result<()> {
    let key = format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    );
    let mut metadata = session.clone();
    metadata.token.clear();
    if store.set(&key, &session.token).is_ok() {
        save_session_at(path, &metadata)
    } else {
        save_session_at(path, session)
    }
}

/// Load a session stored with `save_session_with_store`, migrating a legacy
/// full-token file into the credential store when possible.
pub fn load_session_with_store(
    path: &Path,
    base_url: &str,
    store: &dyn crate::credential_store::CredentialStore,
) -> Option<RemoteSession> {
    let mut session = read_session_at(path, base_url).ok().flatten()?;
    let key = format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    );
    if !session.token.is_empty() {
        if store.set(&key, &session.token).is_ok() {
            let token = session.token.clone();
            session.token.clear();
            let _ = save_session_at(path, &session);
            session.token = token;
        }
        return Some(session);
    }
    session.token = store.get(&key).ok().flatten()?;
    Some(session)
}

/// Read-only variant that distinguishes corruption from absence.
pub fn load_session_with_store_checked(
    path: &Path,
    base_url: &str,
    store: &dyn crate::credential_store::CredentialStore,
) -> io::Result<Option<RemoteSession>> {
    let expected = base_url.trim_end_matches('/');
    let Some(mut session) = read_saved_session_at(path)?
        .filter(|session| session.base_url.trim_end_matches('/') == expected)
    else {
        return Ok(None);
    };
    let key = format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    );
    if !session.token.is_empty() {
        if store.set(&key, &session.token).is_ok() {
            let token = session.token.clone();
            session.token.clear();
            let _ = save_session_at(path, &session);
            session.token = token;
        }
        return Ok(Some(session));
    }
    session.token = match store.get(&key) {
        Ok(Some(token)) => token,
        Ok(None) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(session))
}

/// Load the remembered session for startup (any server) from the store.
pub fn load_any_session_with_store(
    path: &Path,
    store: &dyn crate::credential_store::CredentialStore,
) -> io::Result<Option<RemoteSession>> {
    let Some(mut session) = read_saved_session_at(path)? else {
        return Ok(None);
    };
    let key = format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    );
    if !session.token.is_empty() {
        if store.set(&key, &session.token).is_ok() {
            let token = session.token.clone();
            session.token.clear();
            let _ = save_session_at(path, &session);
            session.token = token;
        }
        return Ok(Some(session));
    }
    session.token = match store.get(&key) {
        Ok(Some(token)) => token,
        Ok(None) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(session))
}

/// Delete both the credential-store secret and its metadata file.
pub fn clear_session_with_store(
    path: &Path,
    session: &RemoteSession,
    store: &dyn crate::credential_store::CredentialStore,
) -> io::Result<()> {
    let key = format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    );
    store.delete(&key)?;
    clear_session_at(path)
}
