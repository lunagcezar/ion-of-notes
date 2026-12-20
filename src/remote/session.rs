use super::*;
use crate::credential_store::{
    CredentialFallback, CredentialStore, CredentialWriteOutcome, write_private_file,
};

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
    let text = serde_json::to_string_pretty(session)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_private_file(path, &text)
}

/// Load a session for `base_url`, ignoring missing/malformed/other-server files.
pub fn load_session_at(path: &Path, base_url: &str) -> Option<RemoteSession> {
    read_session_at(path, base_url).ok().flatten()
}

/// Read a remembered session, distinguishing a missing file from an invalid one.
pub fn read_session_at(path: &Path, base_url: &str) -> io::Result<Option<RemoteSession>> {
    read_filtered_session(path, Some(base_url))
}

fn read_filtered_session(path: &Path, base_url: Option<&str>) -> io::Result<Option<RemoteSession>> {
    Ok(read_saved_session_at(path)?.filter(|session| {
        base_url.is_none_or(|expected| {
            session.base_url.trim_end_matches('/') == expected.trim_end_matches('/')
        })
    }))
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
    store: &dyn CredentialStore,
) -> io::Result<()> {
    match store.set_with_outcome(&credential_key(session), &session.token) {
        Ok(outcome) => {
            if let CredentialWriteOutcome::Fallback(fallback) = &outcome {
                report_fallback(fallback);
            }
            save_metadata(path, session)
        }
        Err(_) => save_session_at(path, session),
    }
}

fn report_fallback(fallback: &CredentialFallback) {
    tracing::warn!(
        path = %fallback.path().display(),
        disabled = fallback.is_disabled(),
        "credential store used the private fallback file"
    );
}

fn credential_key(session: &RemoteSession) -> String {
    format!(
        "{}|{}",
        session.base_url.trim_end_matches('/'),
        session.email.to_lowercase()
    )
}

fn save_metadata(path: &Path, session: &RemoteSession) -> io::Result<()> {
    let mut metadata = session.clone();
    metadata.token.clear();
    save_session_at(path, &metadata)
}

/// Whether a loaded legacy session could complete its credential migration.
#[derive(Debug)]
pub enum CredentialMigration {
    Unnecessary,
    Completed,
    /// The native backend was not used; the full-token metadata file was left
    /// unchanged so a later native migration can still run.
    Fallback(CredentialFallback),
    ProviderUnavailable(io::Error),
    MetadataReplacementFailed(io::Error),
}

impl CredentialMigration {
    pub(crate) fn into_error(self) -> Option<io::Error> {
        let (phase, error) = match self {
            Self::Unnecessary | Self::Completed => return None,
            Self::Fallback(fallback) => {
                report_fallback(&fallback);
                return Some(io::Error::other(format!(
                    "credential migration kept the legacy metadata because the backend used {}",
                    fallback.path().display()
                )));
            }
            Self::ProviderUnavailable(error) => ("credential store migration", error),
            Self::MetadataReplacementFailed(error) => ("credential metadata replacement", error),
        };
        Some(io::Error::new(
            error.kind(),
            format!("{phase} failed: {error}"),
        ))
    }
}

/// A usable session and the result of its best-effort legacy migration.
#[derive(Debug)]
pub struct RememberedSession {
    pub session: RemoteSession,
    pub migration: CredentialMigration,
}

fn resolve_session(
    path: &Path,
    base_url: Option<&str>,
    store: &dyn CredentialStore,
) -> io::Result<Option<(RemoteSession, bool)>> {
    let Some(mut session) = read_filtered_session(path, base_url)? else {
        return Ok(None);
    };
    if !session.token.is_empty() {
        return Ok(Some((session, true)));
    }
    let Some(token) = store.get(&credential_key(&session))? else {
        return Ok(None);
    };
    session.token = token;
    Ok(Some((session, false)))
}

/// Read a remembered session and report any attempted legacy migration.
/// `base_url` filters the stored session when the caller selected a server.
pub fn load_remembered_session(
    path: &Path,
    base_url: Option<&str>,
    store: &dyn CredentialStore,
) -> io::Result<Option<RememberedSession>> {
    let Some((session, legacy)) = resolve_session(path, base_url, store)? else {
        return Ok(None);
    };
    let migration = if !legacy {
        CredentialMigration::Unnecessary
    } else {
        match store.set_with_outcome(&credential_key(&session), &session.token) {
            Ok(CredentialWriteOutcome::Native) => {
                let publish = read_saved_session_at(path).and_then(|current| {
                    if current.as_ref() != Some(&session) {
                        return Err(io::Error::other(
                            "remembered session changed during migration",
                        ));
                    }
                    save_metadata(path, &session)
                });
                match publish {
                    Ok(()) => CredentialMigration::Completed,
                    Err(error) => CredentialMigration::MetadataReplacementFailed(error),
                }
            }
            Ok(CredentialWriteOutcome::Fallback(fallback)) => {
                CredentialMigration::Fallback(fallback)
            }
            Err(error) => CredentialMigration::ProviderUnavailable(error),
        }
    };
    Ok(Some(RememberedSession { session, migration }))
}

fn usable_session(loaded: RememberedSession) -> RemoteSession {
    if let Some(error) = loaded.migration.into_error() {
        tracing::warn!(kind = ?error.kind(), "remembered credential migration remains incomplete");
    }
    loaded.session
}

/// Load a session stored with `save_session_with_store`, migrating a legacy
/// full-token file into the credential store when possible.
pub fn load_session_with_store(
    path: &Path,
    base_url: &str,
    store: &dyn CredentialStore,
) -> Option<RemoteSession> {
    load_remembered_session(path, Some(base_url), store)
        .ok()
        .flatten()
        .map(usable_session)
}

/// Read-only variant that distinguishes corruption from absence.
pub fn load_session_with_store_checked(
    path: &Path,
    base_url: &str,
    store: &dyn CredentialStore,
) -> io::Result<Option<RemoteSession>> {
    Ok(resolve_session(path, Some(base_url), store)?.map(|(session, _)| session))
}

/// Load the remembered session for startup (any server) from the store.
pub fn load_any_session_with_store(
    path: &Path,
    store: &dyn CredentialStore,
) -> io::Result<Option<RemoteSession>> {
    Ok(load_remembered_session(path, None, store)?.map(usable_session))
}

/// Delete both the credential-store secret and its metadata file.
pub fn clear_session_with_store(
    path: &Path,
    session: &RemoteSession,
    store: &dyn CredentialStore,
) -> io::Result<()> {
    let secret = store.delete(&credential_key(session));
    let metadata = clear_session_at(path);
    match (secret, metadata) {
        (Ok(()), result) => result,
        (Err(error), Ok(())) => Err(io::Error::new(
            error.kind(),
            format!("credential store removal failed: {error}"),
        )),
        (Err(secret_error), Err(file_error)) => Err(io::Error::new(
            file_error.kind(),
            format!(
                "credential store removal failed: {secret_error}; session file removal failed: {file_error}"
            ),
        )),
    }
}
