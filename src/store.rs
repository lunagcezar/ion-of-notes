//! JSON persistence and the persistence **ports** of the application.
//!
//! `WorkspaceStore` and `CollabStore` are the abstractions the server depends
//! on (ports and adapters / Dependency Inversion). `JsonStore` and
//! `JsonCollabStore` are the default file adapters; `NoStore` and
//! `NoCollabStore` are null objects for in-memory servers and tests. Swapping
//! the JSON files for another backend means writing new adapters, not editing
//! the server.

use crate::collab::{CollabState, PageVersion};
use crate::lock::LockExt;
use crate::model::{Page, Workspace};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub mod pool;
pub mod sqlite;
pub use sqlite::SqliteStore;
#[cfg(feature = "postgres")]
pub mod postgres;
#[cfg(feature = "postgres")]
pub use postgres::PostgresStore;
#[cfg(feature = "redis")]
pub mod redis_store;
#[cfg(feature = "redis")]
pub use redis_store::RedisRateLimitStore;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Base directory selected for local application data.
pub fn data_base() -> PathBuf {
    if let Some(root) = profile_override() {
        return root;
    }
    #[cfg(windows)]
    {
        absolute_env_path("LOCALAPPDATA")
            .or_else(|| absolute_env_path("USERPROFILE").map(|home| home.join("AppData/Local")))
            .unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(preferred) = absolute_env_path("XDG_DATA_HOME") {
            return preferred;
        }
        let home = absolute_env_path("HOME");
        let preferred = home
            .as_ref()
            .map(|home| home.join(".local/share"))
            .unwrap_or_else(std::env::temp_dir);
        if matches!(preferred.join("ion-of-notes").symlink_metadata(), Err(error) if error.kind() == io::ErrorKind::NotFound)
            && let Some(home) = home
            && [
                "workspace.json",
                "workspaces.json",
                "collab.json",
                "remote-session.json",
                "uploads",
            ]
            .iter()
            .any(|name| home.join("ion-of-notes").join(name).exists())
        {
            return home;
        }
        preferred
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    absolute_env_path("HOME").unwrap_or_else(std::env::temp_dir)
}

fn profile_override() -> Option<PathBuf> {
    std::env::var_os("ION_OF_NOTES_DATA_DIR").map(PathBuf::from)
}

fn absolute_env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Directory for desktop configuration. Credentials and workspace content
/// stay in the application data directory.
pub fn config_directory() -> PathBuf {
    let base = profile_override().unwrap_or_else(|| {
        #[cfg(windows)]
        let config = absolute_env_path("APPDATA")
            .or_else(|| absolute_env_path("USERPROFILE").map(|home| home.join("AppData/Roaming")));
        #[cfg(target_os = "linux")]
        let config = absolute_env_path("XDG_CONFIG_HOME")
            .or_else(|| absolute_env_path("HOME").map(|home| home.join(".config")));
        #[cfg(not(any(windows, target_os = "linux")))]
        let config = None;
        config.unwrap_or_else(data_base)
    });
    base.join("ion-of-notes")
}

/// Directory holding the local profile and upload bodies.
pub fn data_directory() -> PathBuf {
    data_base().join("ion-of-notes")
}

/// The default location of the JSON workspace file.
///
/// This is an infrastructure decision owned by the persistence adapter, not
/// by the presentation layer; the composition root (`app`) is its only caller.
pub fn data_path() -> PathBuf {
    data_directory().join("workspace.json")
}

/// The default local desktop SQLite database.
pub fn desktop_database_path() -> PathBuf {
    data_directory().join("ion-of-notes.sqlite3")
}

/// The default upload body directory, derived from the same data root.
pub fn uploads_dir() -> PathBuf {
    data_directory().join("uploads")
}

/// Ensure a writable directory, reject files/symlinks, and verify the upload
/// root stays inside an explicitly configured application data root.
pub fn validate_upload_directory(path: &Path) -> io::Result<()> {
    if let Some(root) = std::env::var_os("ION_OF_NOTES_DATA_DIR") {
        let root = PathBuf::from(root);
        if !path.starts_with(&root) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "upload directory {} is outside the configured data root {}",
                    path.display(),
                    root.display()
                ),
            ));
        }
    }
    validate_writable_directory(path)
}

/// Validate that a directory exists (or can be created), is not a symlink and
/// accepts a write probe. Used for uploads and shared content mounts.
pub(crate) fn validate_writable_directory(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "upload path must be a regular directory",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir_all(path)?,
        Err(error) => return Err(error),
    }
    let probe = path.join(format!(".write-probe-{}", uuid::Uuid::new_v4()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)?;
    let result = file.write_all(b"ok").and_then(|()| file.sync_all());
    drop(file);
    let _ = fs::remove_file(&probe);
    result
}

/// The default location of the JSON collaboration document.
///
/// Kept beside `workspace.json` but in its own file, so a corrupt
/// collaboration document cannot destroy pages (spec-019).
pub fn collab_path() -> PathBuf {
    data_path().with_file_name("collab.json")
}

/// The default location of the multi-workspace catalog (spec-058).
pub fn catalog_path() -> PathBuf {
    data_path().with_file_name("workspaces.json")
}

/// Persistence port for workspace snapshots.
///
/// The trait is deliberately small (Interface Segregation): the core only
/// needs to persist a snapshot after a successful mutation.
pub trait WorkspaceStore: Send + Sync {
    /// Persist one full workspace snapshot.
    fn persist(&self, workspace: &Workspace) -> io::Result<()>;

    /// Reload the last durable workspace snapshot, when the adapter supports it.
    fn load(&self) -> io::Result<Option<Workspace>> {
        Ok(None)
    }
}

/// Persistence port for collaboration state.
pub trait CollabStore: Send + Sync {
    /// Persist one full collaboration snapshot.
    ///
    /// Durable adapters accept identical retries and prune revisions omitted
    /// from the snapshot. A retained (page ID, version) pair is immutable.
    /// Conflicting contents or duplicate incoming keys fail the whole write.
    fn persist(&self, state: &CollabState) -> io::Result<()>;

    /// Reload the last durable collaboration snapshot, when supported.
    fn load(&self) -> io::Result<Option<CollabState>> {
        Ok(None)
    }
}

#[derive(serde::Deserialize)]
struct StoredHistory {
    #[serde(default)]
    versions: Vec<PageVersion>,
}

fn validate_history(previous: &[PageVersion], incoming: &[PageVersion]) -> io::Result<()> {
    HistoryDelta::between(previous, incoming).map(drop)
}

struct HistoryDelta<'a> {
    pruned: std::collections::HashMap<(&'a str, u64), &'a PageVersion>,
    appended: Vec<&'a PageVersion>,
}

impl<'a> HistoryDelta<'a> {
    fn between(previous: &'a [PageVersion], incoming: &'a [PageVersion]) -> io::Result<Self> {
        let mut pruned: std::collections::HashMap<_, _> = previous
            .iter()
            .map(|revision| ((revision.page_id.as_str(), revision.version), revision))
            .collect();
        let mut seen = std::collections::HashSet::with_capacity(incoming.len());
        let mut appended = Vec::new();
        for revision in incoming {
            let key = (revision.page_id.as_str(), revision.version);
            if !seen.insert(key) {
                return Err(history_conflict("duplicate", revision));
            }
            match pruned.remove(&key) {
                Some(stored) if stored != revision => {
                    return Err(history_conflict("conflicting", revision));
                }
                Some(_) => {}
                None => appended.push(revision),
            }
        }
        Ok(Self { pruned, appended })
    }
}

fn history_conflict(reason: &str, revision: &PageVersion) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "{reason} history revision {} for page {}",
            revision.version, revision.page_id
        ),
    )
}

/// Atomic snapshot port for adapters that can commit both documents together.
pub trait SnapshotStore: Send + Sync {
    /// Persist workspace and collaboration state in one durable commit.
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()>;

    /// Persist one page (plus workspace metadata and collaboration state).
    ///
    /// Adapters that store whole documents can use the default full snapshot.
    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        let _ = page_id;
        self.persist_snapshots(workspace, collab)
    }

    /// Persist one block plus its page metadata and collaboration state.
    ///
    /// Adapters without a block table can fall back to the page write.
    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        let _ = block_id;
        self.persist_page(workspace, collab, page_id)
    }
}

/// Authoritative collaborative document changes committed with a cluster
/// snapshot (ADR-025). The workspace, collaboration, outbox, outcome and CRDT
/// documents share one transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClusterCrdtChanges {
    pub documents: Vec<(String, Vec<u8>)>,
    pub removed: Vec<String>,
}

impl ClusterCrdtChanges {
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty() && self.removed.is_empty()
    }
}

/// Authoritative document revisions and row identities read cheaply without
/// loading documents. Markers change on every committed rewrite even when a
/// logical document version counter (for example collaboration membership
/// shares) stays unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterRevisions {
    pub workspace: u64,
    pub collaboration: u64,
    pub workspace_marker: String,
    pub collaboration_marker: String,
}

/// Workspace and collaboration state loaded from one committed snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterSnapshot {
    pub workspace: Workspace,
    pub collaboration: CollabState,
}

/// One committed snapshot paired with the authoritative revisions read from
/// the same repeatable-read transaction (spec 524).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterProjectionSnapshot {
    pub snapshot: ClusterSnapshot,
    pub revisions: ClusterRevisions,
    /// Per-page change markers read with the projection so later revision
    /// changes can load only affected pages (spec 559).
    pub page_markers: Vec<ClusterPageMarker>,
}

/// Stable identity of one page's committed content and block rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPageMarker {
    pub page_id: String,
    pub marker: String,
}

/// One changed page and its new marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPageSnapshot {
    pub page: Page,
    pub marker: String,
}

/// Incremental projection update between a cached projection and the current
/// authoritative snapshot. `workspace_head` contains metadata with no pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterProjectionDelta {
    pub workspace_head: Workspace,
    pub page_order: Vec<String>,
    pub changed_pages: Vec<ClusterPageSnapshot>,
    pub removed_pages: Vec<String>,
    pub collaboration: Option<CollabState>,
    pub revisions: ClusterRevisions,
}

/// Atomic document persistence and ordered publication for a shared workspace.
pub trait ClusterDocumentStore: SnapshotStore {
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        let _ = context;
        self.persist_cluster_documents(workspace_id, workspace, collab, publication, outcome, crdt)
    }

    /// Scoped variant of a fenced write. Adapters may persist only affected
    /// pages/blocks for ordinary edits; the default preserves full-snapshot
    /// behavior so existing adapters remain correct.
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<()> {
        let _ = scope;
        self.persist_cluster_documents_fenced(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )
    }

    /// Fenced scoped write that reports the exact authoritative revisions
    /// committed by this transaction, so the caller can cache its own
    /// projection without a racing follow-up read (spec 524).
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped_revisions(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        self.persist_cluster_documents_fenced_scoped(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )?;
        Ok(None)
    }

    /// Fenced scoped write with the last persisted workspace baseline. Full
    /// snapshot adapters may reuse unchanged rows whose payloads are shared
    /// with that baseline (spec 560).
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped_baseline(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        baseline: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        let _ = baseline;
        self.persist_cluster_documents_fenced_scoped_revisions(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()>;

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<crate::cluster::ClusterMutationOutcome>>;

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<crate::cluster::ClusterPublication>>;

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()>;

    /// Load the authoritative collaborative document state for one page.
    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>>;

    /// Persist one authoritative collaborative document state outside a
    /// workspace mutation transaction (for example when a page seeds lazily).
    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()>;

    fn persist_cluster_crdt_document_fenced(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let _ = context;
        self.persist_cluster_crdt_document(workspace_id, page_id, update)
    }

    /// Load workspace and collaboration state through one consistent snapshot.
    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        Ok(None)
    }

    /// Load one coherent projection snapshot and its authoritative revision
    /// markers from the same transaction. Adapters that cannot provide both
    /// atomically return `None` and the server falls back to a full snapshot
    /// load without caching its markers.
    fn load_cluster_projection(&self) -> io::Result<Option<ClusterProjectionSnapshot>> {
        Ok(None)
    }

    /// Read only the authoritative workspace and collaboration revisions from
    /// one consistent lightweight query. Adapters that cannot answer without a
    /// full snapshot return `None`, preserving the full-load fallback.
    fn cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        Ok(None)
    }

    /// Load only the metadata, changed pages and collaboration document since
    /// a cached coherent projection. Adapters that cannot compare per-page
    /// markers return `None`, preserving the full coherent snapshot fallback.
    fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[ClusterPageMarker],
    ) -> io::Result<Option<ClusterProjectionDelta>> {
        let _ = (previous, known_page_markers);
        Ok(None)
    }

    /// Load every authoritative collaborative document state in the workspace.
    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>>;
}

/// One shared rate-limit decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitHit {
    pub allowed: bool,
    pub retry_after: u64,
}

/// Shared rate-limit store (in-process or SQLite today; Redis later).
pub trait RateLimitStore: Send + Sync {
    /// Account for one request under `key` in a fixed `window_secs` window.
    fn check(&self, key: &str, window_secs: u64, limit: u32, now: u64) -> io::Result<RateLimitHit>;

    /// Readiness probe for the shared store; local stores need no probe.
    fn health(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Null-object adapter: keeps a server purely in memory (tests, previews).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoStore;

impl WorkspaceStore for NoStore {
    fn persist(&self, _workspace: &Workspace) -> io::Result<()> {
        Ok(())
    }
}

/// Null-object adapter for collaboration state.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCollabStore;

impl CollabStore for NoCollabStore {
    fn persist(&self, _state: &CollabState) -> io::Result<()> {
        Ok(())
    }
}

/// JSON-file adapter for workspace snapshots.
#[derive(Debug, Clone)]
pub struct JsonStore {
    path: PathBuf,
}

impl JsonStore {
    /// Create an adapter that persists to `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The file this adapter writes to.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl WorkspaceStore for JsonStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        save(&self.path, workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        match load(&self.path) {
            Ok(workspace) => Ok(Some(workspace)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// JSON-file adapter for collaboration state.
#[derive(Debug, Clone)]
pub struct JsonCollabStore {
    path: PathBuf,
}

impl JsonCollabStore {
    /// Create an adapter that persists to `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The file this adapter writes to.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl CollabStore for JsonCollabStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        save_collab(&self.path, state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        match load_collab(&self.path) {
            Ok(collab) => Ok(Some(collab)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Write a JSON document through a sibling temporary file, then move it into
/// place. An interrupted save cannot leave a truncated target behind.
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    {
        let file = fs::File::create(&temporary)?;
        let mut writer = io::BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, value)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        writer.flush()?;
    }
    match fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::AlreadyExists | io::ErrorKind::PermissionDenied
            ) =>
        {
            // Some platforms cannot replace an existing file in one rename.
            // Keep the previous document as a sibling backup until the new
            // file is in place; never copy over the live file in place.
            let backup = path.with_extension("bak");
            let _ = fs::remove_file(&backup);
            if path.exists() {
                fs::rename(path, &backup)?;
            }
            match fs::rename(&temporary, path) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(error) => {
                    let _ = fs::rename(&backup, path);
                    Err(error)
                }
            }
        }
        Err(error) => Err(error),
    }
}

/// Read one JSON document.
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write a workspace snapshot as pretty-printed JSON.
pub fn save(path: &Path, workspace: &Workspace) -> io::Result<()> {
    write_json(path, workspace)
}

/// Read a workspace snapshot from JSON.
pub fn load(path: &Path) -> io::Result<Workspace> {
    let mut workspace: Workspace = read_json(path)?;
    workspace.normalize_legacy_icons();
    Ok(workspace)
}

/// Load the workspace, or create and save a neutral demo workspace.
///
/// Only a missing file seeds a new workspace. A corrupt, unreadable or
/// permission-denied file is an error: overwriting it would destroy the only
/// recovery evidence.
pub fn load_or_seed(path: &Path) -> io::Result<Workspace> {
    match load(path) {
        Ok(workspace) => Ok(workspace),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let workspace = Workspace::seed("ion-of-notes");
            save(path, &workspace)?;
            Ok(workspace)
        }
        Err(error) => Err(error),
    }
}

/// Load the workspace catalog, migrating the current single workspace when the
/// catalog file does not exist yet (spec-058).
pub fn load_catalog_or_seed(
    path: &Path,
    workspace_path: &Path,
) -> io::Result<crate::model::WorkspaceCatalog> {
    match read_json::<crate::model::WorkspaceCatalog>(path) {
        Ok(catalog) if !catalog.workspaces.is_empty() => {
            let mut catalog = catalog;
            for workspace in &mut catalog.workspaces {
                workspace.normalize_legacy_icons();
            }
            Ok(catalog)
        }
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "workspace catalog is empty",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let workspace = load_or_seed(workspace_path)?;
            let catalog = crate::model::WorkspaceCatalog::new(workspace);
            save_catalog(path, &catalog)?;
            Ok(catalog)
        }
        Err(error) => Err(error),
    }
}

/// Write the workspace catalog as pretty-printed JSON.
pub fn save_catalog(path: &Path, catalog: &crate::model::WorkspaceCatalog) -> io::Result<()> {
    write_json(path, catalog)
}

/// Write a collaboration snapshot: metadata stays in the JSON document while
/// each page revision is stored in one incremental history file (spec-370).
pub fn save_collab(path: &Path, state: &CollabState) -> io::Result<()> {
    let _guard = COLLAB_FILE.lock_or_log();
    let history_dir = history_dir(path);
    let legacy = match read_json::<CollabState>(path) {
        Ok(metadata) => metadata.versions,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    let history_existed = history_dir.exists();
    let previous = if history_existed {
        read_history_dir(path)?
    } else {
        legacy
    };
    validate_history(&previous, &state.versions)?;
    let existing: std::collections::HashSet<(String, u64)> = previous
        .iter()
        .map(|revision| (revision.page_id.clone(), revision.version))
        .collect();
    let incoming: std::collections::HashSet<(String, u64)> = state
        .versions
        .iter()
        .map(|revision| (revision.page_id.clone(), revision.version))
        .collect();
    if !state.versions.is_empty() || history_dir.exists() {
        fs::create_dir_all(&history_dir)?;
        // Write new revision files first; unchanged files are never rewritten.
        for revision in &state.versions {
            if !history_existed || !existing.contains(&(revision.page_id.clone(), revision.version))
            {
                write_json(
                    &history_file(path, &revision.page_id, revision.version),
                    revision,
                )?;
            }
        }
        for revision in &previous {
            if !incoming.contains(&(revision.page_id.clone(), revision.version)) {
                let _ = fs::remove_file(history_file(path, &revision.page_id, revision.version));
            }
        }
        let keys: Vec<(String, u64)> = state
            .versions
            .iter()
            .map(|revision| (revision.page_id.clone(), revision.version))
            .collect();
        write_json(&history_index(path), &keys)?;
    }
    let mut metadata = state.clone();
    metadata.versions.clear();
    write_json(path, &metadata)
}

fn history_dir(path: &Path) -> std::path::PathBuf {
    path.with_extension("history")
}

fn history_index(path: &Path) -> std::path::PathBuf {
    history_dir(path).join("index.json")
}

fn history_file(path: &Path, page_id: &str, version: u64) -> std::path::PathBuf {
    history_dir(path).join(format!(
        "{}-{version}.json",
        crate::auth::hash_token(page_id)
    ))
}

fn read_history_dir(path: &Path) -> io::Result<Vec<PageVersion>> {
    let keys: Vec<(String, u64)> = read_json(&history_index(path))?;
    let mut versions = Vec::with_capacity(keys.len());
    for (page_id, version) in keys {
        versions.push(read_json::<PageVersion>(&history_file(
            path, &page_id, version,
        ))?);
    }
    Ok(versions)
}

// Coordinate validation and replacement between handles in the local process.
static COLLAB_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Read a collaboration snapshot from JSON, combining metadata with the
/// incremental history files (or a legacy inline versions vector).
pub fn load_collab(path: &Path) -> io::Result<CollabState> {
    let _guard = COLLAB_FILE.lock_or_log();
    let mut state: CollabState = read_json(path)?;
    if history_dir(path).exists() {
        state.versions = read_history_dir(path)?;
    }
    Ok(state)
}

/// Load collaboration state, or create and save the documented seed when the
/// file does not exist.
///
/// Any other error (corrupt JSON, permissions, I/O) is returned and the
/// existing file is left untouched (spec-139); it must never be replaced by a
/// fresh empty collaboration document.
pub fn load_collab_or_seed(path: &Path) -> io::Result<CollabState> {
    match load_collab(path) {
        Ok(state) => Ok(state),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let state = CollabState::new();
            save_collab(path, &state)?;
            Ok(state)
        }
        Err(error) => Err(error),
    }
}
