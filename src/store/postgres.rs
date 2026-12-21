//! PostgreSQL adapters for workspace, collaboration and auth (spec-137).
//!
//! Enabled with `--features postgres`; selected at startup through
//! `ION_OF_NOTES_POSTGRES_URL`. The schema mirrors the SQLite tables, including
//! page rows without blocks and one `workspace_blocks` row per block.

use crate::auth::{Account, AuthStore, EmailToken, EmailTokenPurpose, Session};
use crate::cluster::{
    ClusterMutationOutcome, ClusterPublication, ClusterWriteContext, ClusterWriteScope,
};
use crate::collab::CollabState;
use crate::model::{
    Block, CommentDto, DataSource, Database, FileUpload, Page, View, Workspace, WorkspaceSettings,
    now_iso,
};
use crate::store::ClusterSnapshot;
use crate::store::{
    ClusterCrdtChanges, ClusterDocumentStore, CollabStore, SnapshotStore, StoredHistory,
    WorkspaceStore,
};
use postgres::{Client, NoTls, Transaction};
use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::Arc;
use std::time::Duration;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS workspace_meta (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS workspace_pages (
    id TEXT PRIMARY KEY,
    position BIGINT NOT NULL,
    json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS workspace_pages_position ON workspace_pages(position);
CREATE TABLE IF NOT EXISTS workspace_blocks (
    id TEXT PRIMARY KEY,
    page_id TEXT NOT NULL,
    parent_id TEXT,
    position BIGINT NOT NULL,
    json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS workspace_blocks_parent
    ON workspace_blocks(page_id, parent_id, position);
CREATE TABLE IF NOT EXISTS collab (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY,
    member_id TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    member_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_member ON sessions(member_id);
CREATE INDEX IF NOT EXISTS sessions_expires_at ON sessions(expires_at);
CREATE TABLE IF NOT EXISTS email_tokens (
    token_hash TEXT PRIMARY KEY,
    email TEXT NOT NULL,
    purpose TEXT NOT NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    consumed_at TEXT
);
CREATE INDEX IF NOT EXISTS email_tokens_email ON email_tokens(email);
CREATE TABLE IF NOT EXISTS email_verified (
    email TEXT PRIMARY KEY
);
CREATE TABLE IF NOT EXISTS collab_versions (
    id BIGSERIAL PRIMARY KEY,
    page_id TEXT NOT NULL,
    version BIGINT NOT NULL,
    title TEXT NOT NULL,
    actor TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    UNIQUE (page_id, version)
);
";

/// Ordered PostgreSQL migration runner (spec-365). The schema version is
/// guarded by an advisory transaction lock so concurrent startups serialize.
fn apply_postgres_migrations(client: &mut Client) -> io::Result<()> {
    let mut transaction = client.transaction().map_err(io::Error::other)?;
    transaction
        .batch_execute("SELECT pg_advisory_xact_lock(4242424242);")
        .map_err(io::Error::other)?;
    transaction
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                description TEXT NOT NULL,
                applied_at TEXT NOT NULL
            );",
        )
        .map_err(io::Error::other)?;
    let current: i32 = transaction
        .query_one(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            &[],
        )
        .map_err(io::Error::other)?
        .get(0);
    let latest = 10i32;
    if current > latest {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("database schema version {current} is newer than supported version {latest}"),
        ));
    }
    if current < 1 {
        transaction
            .batch_execute(SCHEMA)
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&1i32, &"baseline schema", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 2 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS collab_versions (
                    id BIGSERIAL PRIMARY KEY,
                    page_id TEXT NOT NULL,
                    version BIGINT NOT NULL,
                    title TEXT NOT NULL,
                    actor TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    snapshot TEXT NOT NULL,
                    UNIQUE (page_id, version)
                )",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&2i32, &"incremental collab versions", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 3 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_publications (
                    sequence BIGSERIAL PRIMARY KEY,
                    workspace_id TEXT NOT NULL,
                    publication_id TEXT NOT NULL,
                    event_json TEXT NOT NULL,
                    UNIQUE (workspace_id, publication_id)
                );
                CREATE INDEX IF NOT EXISTS cluster_publications_workspace
                    ON cluster_publications(workspace_id, sequence)",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&3i32, &"cluster publication records", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 4 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_mutations (
                    workspace_id TEXT NOT NULL,
                    member_id TEXT NOT NULL,
                    mutation_id TEXT NOT NULL,
                    outcome_json TEXT NOT NULL,
                    PRIMARY KEY (workspace_id, member_id, mutation_id)
                )",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&4i32, &"cluster mutation outcomes", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 5 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_crdt_documents (
                    workspace_id TEXT NOT NULL,
                    page_id TEXT NOT NULL,
                    update_blob BYTEA NOT NULL,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (workspace_id, page_id)
                )",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&5i32, &"cluster collaborative documents", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 6 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_workspace_leases (
                    workspace_id TEXT PRIMARY KEY,
                    owner TEXT NOT NULL,
                    token TEXT NOT NULL DEFAULT '',
                    expires_at_ms BIGINT NOT NULL,
                    revision BIGINT NOT NULL DEFAULT 0
                );
                CREATE TABLE IF NOT EXISTS cluster_worker_leases (
                    job_id TEXT PRIMARY KEY,
                    owner TEXT NOT NULL,
                    generation BIGINT NOT NULL,
                    expires_at_ms BIGINT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS cluster_event_sequences (
                    workspace_id TEXT PRIMARY KEY,
                    last_seq BIGINT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS cluster_events (
                    workspace_id TEXT NOT NULL,
                    seq BIGINT NOT NULL,
                    publication_id TEXT,
                    event_json TEXT NOT NULL,
                    PRIMARY KEY (workspace_id, seq),
                    UNIQUE (workspace_id, publication_id)
                );
                CREATE TABLE IF NOT EXISTS cluster_content_objects (
                    workspace_id TEXT NOT NULL,
                    upload_id TEXT NOT NULL,
                    bytes BYTEA NOT NULL,
                    PRIMARY KEY (workspace_id, upload_id)
                )",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&6i32, &"cluster shared coordination adapters", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 7 {
        transaction
            .batch_execute(
                "ALTER TABLE cluster_content_objects
                 ADD COLUMN IF NOT EXISTS size_bytes BIGINT;
                 CREATE OR REPLACE FUNCTION cluster_content_size_bytes() RETURNS trigger
                 LANGUAGE plpgsql AS $$
                 BEGIN
                     NEW.size_bytes := octet_length(NEW.bytes);
                     RETURN NEW;
                 END;
                 $$;
                 DROP TRIGGER IF EXISTS cluster_content_size_bytes ON cluster_content_objects;
                 CREATE TRIGGER cluster_content_size_bytes
                 BEFORE INSERT OR UPDATE OF bytes ON cluster_content_objects
                 FOR EACH ROW EXECUTE FUNCTION cluster_content_size_bytes()",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&7i32, &"cluster content size metadata", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 8 {
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_event_publications (
                    workspace_id TEXT NOT NULL,
                    publication_id TEXT NOT NULL,
                    seq BIGINT NOT NULL,
                    PRIMARY KEY (workspace_id, publication_id)
                )",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&8i32, &"durable cluster publication identities", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 9 {
        // Backfill identities for events published by schema-v7 nodes. A newer
        // node also discovers later legacy rows at publish time, so a rolling
        // mixed-version upgrade cannot leave a pending publication blocked by
        // the cluster_events unique constraint (spec 485).
        transaction
            .batch_execute(
                "INSERT INTO cluster_event_publications (workspace_id, publication_id, seq)
                 SELECT workspace_id, publication_id, seq
                 FROM cluster_events
                 WHERE publication_id IS NOT NULL
                 ON CONFLICT (workspace_id, publication_id) DO NOTHING",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[
                    &9i32,
                    &"backfill legacy cluster publication identities",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    if current < 10 {
        transaction
            .batch_execute(
                "ALTER TABLE cluster_event_publications
                    ADD COLUMN IF NOT EXISTS recorded_at_ms BIGINT NOT NULL DEFAULT 0;
                 UPDATE cluster_event_publications
                 SET recorded_at_ms = (extract(epoch FROM clock_timestamp()) * 1000)::bigint
                 WHERE recorded_at_ms = 0",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[
                    &10i32,
                    &"bounded cluster publication identity retention",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    transaction.commit().map_err(io::Error::other)
}

/// PostgreSQL implementation of the persistence and auth ports.
#[derive(Clone)]
pub struct PostgresStore {
    pool: Arc<crate::store::pool::Pool<Client>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WorkspaceMeta {
    name: String,
    version: u64,
    settings: WorkspaceSettings,
    #[serde(default)]
    databases: Vec<Database>,
    #[serde(default)]
    data_sources: Vec<DataSource>,
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    comments: Vec<CommentDto>,
    #[serde(default)]
    file_uploads: Vec<FileUpload>,
    #[serde(default)]
    assets: Vec<crate::model::ImageAsset>,
}

impl WorkspaceMeta {
    fn from_workspace(workspace: &Workspace) -> Self {
        Self {
            name: workspace.name.clone(),
            version: workspace.version,
            settings: workspace.settings.clone(),
            databases: workspace.databases.clone(),
            data_sources: workspace.data_sources.clone(),
            views: workspace.views.clone(),
            comments: workspace.comments.clone(),
            file_uploads: workspace.file_uploads.clone(),
            assets: workspace.assets.clone(),
        }
    }

    fn into_workspace(self, pages: Vec<Page>) -> Workspace {
        Workspace::from_stored_parts(
            self.name,
            pages,
            self.version,
            self.settings,
            self.databases,
            self.data_sources,
            self.views,
            self.comments,
            self.file_uploads,
            self.assets,
        )
    }
}

impl PostgresStore {
    /// Connect and ensure the schema. Uses `ION_OF_NOTES_POSTGRES_POOL_SIZE`
    /// (default 8) and a 5 s acquire timeout for pooled connections.
    pub fn open(url: &str) -> io::Result<Self> {
        let max = std::env::var("ION_OF_NOTES_POSTGRES_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| (1..=64).contains(value))
            .unwrap_or(8);
        let url = url.to_string();
        let factory_url = url.clone();
        let pool = crate::store::pool::Pool::with_deadline_factory(
            max,
            Duration::from_secs(5),
            move |remaining| {
                let budget = remaining
                    .min(Duration::from_secs(5))
                    .max(Duration::from_millis(1));
                let mut config = factory_url
                    .parse::<postgres::Config>()
                    .map_err(io::Error::other)?;
                config.application_name("ion-of-notes");
                let configured = config
                    .get_connect_timeout()
                    .copied()
                    .unwrap_or(Duration::from_secs(5));
                let connect_timeout = configured.min(budget).max(Duration::from_millis(1));
                config.connect_timeout(connect_timeout);
                let configured_tcp = config
                    .get_tcp_user_timeout()
                    .copied()
                    .unwrap_or(Duration::from_secs(5));
                let tcp_timeout = configured_tcp.min(budget).max(Duration::from_millis(1));
                config.tcp_user_timeout(tcp_timeout);
                config.connect(NoTls).map_err(io::Error::other)
            },
            |client| !client.is_closed(),
        );
        {
            let mut client = pool.checkout()?;
            apply_postgres_migrations(&mut client)?;
        }
        let _ = url;
        Ok(Self { pool })
    }

    /// Shared connection pool for cluster coordination adapters.
    pub(crate) fn pool(&self) -> Arc<crate::store::pool::Pool<Client>> {
        Arc::clone(&self.pool)
    }

    /// Shared coordination adapters backed by the same PostgreSQL pool.
    #[cfg(feature = "postgres")]
    pub fn shared_adapters(&self) -> crate::cluster::PostgresSharedAdapters {
        crate::cluster::PostgresSharedAdapters::from_store(self)
    }

    /// Load the workspace snapshot, if present, from one repeatable-read
    /// transaction so metadata, pages and blocks cannot mix commits.
    pub fn load_workspace(&self) -> io::Result<Option<Workspace>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(workspace)
    }

    /// Load workspace and collaboration state from one committed snapshot.
    pub fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        let collaboration = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        match (workspace, collaboration) {
            (Some(workspace), Some(collaboration)) => Ok(Some(ClusterSnapshot {
                workspace,
                collaboration,
            })),
            _ => Ok(None),
        }
    }

    /// Atomically initialize missing workspace/collaboration documents under a
    /// database advisory lock, then return both through one fresh
    /// repeatable-read snapshot.
    ///
    /// Initialization ownership is acquired and released in a READ COMMITTED
    /// transaction so the later repeatable-read transaction establishes its
    /// snapshot after any initialization commit it waited for. Existing
    /// documents are never read inside the lock-holding transaction, so a
    /// startup racing active mutations still returns a single committed state.
    pub fn initialize_or_load_snapshot<FW, FC>(
        &self,
        load_workspace: FW,
        load_collab: FC,
    ) -> io::Result<(Workspace, CollabState)>
    where
        FW: FnOnce() -> io::Result<Workspace>,
        FC: FnOnce() -> io::Result<CollabState>,
    {
        let mut client = self.pool.checkout()?;
        {
            let mut transaction = client.transaction().map_err(io::Error::other)?;
            transaction
                .execute("SELECT pg_advisory_xact_lock(4242424243)", &[])
                .map_err(io::Error::other)?;
            let workspace_exists: bool = transaction
                .query_one(
                    "SELECT EXISTS(SELECT 1 FROM workspace_meta WHERE id = 1)",
                    &[],
                )
                .map_err(io::Error::other)?
                .get(0);
            let collab_exists: bool = transaction
                .query_one("SELECT EXISTS(SELECT 1 FROM collab WHERE id = 1)", &[])
                .map_err(io::Error::other)?
                .get(0);
            if !workspace_exists {
                let seeded = load_workspace()?;
                write_meta(&mut transaction, &WorkspaceMeta::from_workspace(&seeded))?;
                write_all_pages(&mut transaction, &seeded)?;
            }
            if !collab_exists {
                let seeded = load_collab()?;
                write_collab(&mut transaction, &seeded)?;
            }
            transaction.commit().map_err(io::Error::other)?;
        }
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        let collaboration = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        match (workspace, collaboration) {
            (Some(workspace), Some(collaboration)) => Ok((workspace, collaboration)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "cluster snapshot initialization did not produce both documents",
            )),
        }
    }

    /// Persist one workspace snapshot.
    pub fn persist_workspace(&self, workspace: &Workspace) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        write_all_pages(&mut transaction, workspace)?;
        transaction.commit().map_err(io::Error::other)
    }

    /// Load the collaboration document, if present, from one repeatable-read
    /// transaction so metadata and history versions share one snapshot.
    pub fn load_collab(&self) -> io::Result<Option<CollabState>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let collab = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(collab)
    }

    /// Persist one collaboration snapshot.
    pub fn persist_collab(&self, state: &CollabState) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_collab(&mut transaction, state)?;
        transaction.commit().map_err(io::Error::other)
    }
}

impl WorkspaceStore for PostgresStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        self.persist_workspace(workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        self.load_workspace()
    }
}

impl CollabStore for PostgresStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        self.persist_collab(state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        self.load_collab()
    }
}

impl ClusterDocumentStore for PostgresStore {
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.persist_cluster_documents_fenced_scoped(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            &ClusterWriteScope::Full,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        validate_cluster_write_start(&mut transaction, context, workspace_id)?;
        persist_cluster_documents_in_transaction_scoped(
            &mut transaction,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )?;
        validate_cluster_write_commit(&mut transaction, context, workspace_id)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        persist_cluster_documents_in_transaction(
            &mut transaction,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )?;
        transaction.commit().map_err(io::Error::other)
    }

    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        PostgresStore::load_cluster_snapshot(self)
    }

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        let mut client = self.pool.checkout()?;
        client
            .query_opt(
                "SELECT outcome_json FROM cluster_mutations
             WHERE workspace_id = $1 AND member_id = $2 AND mutation_id = $3",
                &[&workspace_id, &member_id, &id],
            )
            .map_err(io::Error::other)?
            .map(|row| serde_json::from_str(row.get(0)).map_err(io::Error::other))
            .transpose()
    }

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<ClusterPublication>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut client = self.pool.checkout()?;
        client
            .query(
                "SELECT publication_id, event_json FROM cluster_publications
                 WHERE workspace_id = $1 ORDER BY sequence LIMIT $2",
                &[&workspace_id, &limit],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| ClusterPublication::from_storage(row.get(0), row.get(1)))
            .collect()
    }

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM cluster_publications WHERE workspace_id = $1 AND publication_id = $2",
                &[&workspace_id, &id],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query_opt(
                "SELECT update_blob FROM cluster_crdt_documents
                 WHERE workspace_id = $1 AND page_id = $2",
                &[&workspace_id, &page_id],
            )
            .map_err(io::Error::other)?
            .map(|row| row.get(0)))
    }

    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, &page_id, &update, &now_iso()],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn persist_cluster_crdt_document_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        validate_cluster_write_start(&mut transaction, context, workspace_id)?;
        transaction
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, &page_id, &update, &now_iso()],
            )
            .map_err(io::Error::other)?;
        validate_cluster_write_commit(&mut transaction, context, workspace_id)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>> {
        let mut client = self.pool.checkout()?;
        client
            .query(
                "SELECT page_id, update_blob FROM cluster_crdt_documents
                 WHERE workspace_id = $1 ORDER BY page_id",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| Ok((row.get(0), row.get(1))))
            .collect()
    }
}

fn validate_cluster_write_start(
    transaction: &mut Transaction<'_>,
    context: &ClusterWriteContext,
    workspace_id: &str,
) -> io::Result<()> {
    if context.workspace_id != workspace_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cluster write context does not match the workspace",
        ));
    }
    let row = transaction
        .query_opt(
            "SELECT owner, token, expires_at_ms
             FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cluster write requires an active workspace lease",
            )
        })?;
    let owner: String = row.get(0);
    let token: String = row.get(1);
    let expires_at_ms = u64::try_from(row.get::<_, i64>(2)).unwrap_or(0);
    let now = crate::cluster::postgres::db_now_ms(transaction)?;
    if owner != context.node_id || token != context.lease_token || expires_at_ms <= now {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cluster write lease is expired or owned by another fencing token",
        ));
    }
    // Lock both authoritative revision rows in a fixed order before checking
    // expected revisions. Concurrent writers sharing one lease then serialize
    // here, and the second observes the first commit and is rejected instead
    // of both accepting conflicting documents (spec 487 / R14-03).
    let workspace_revision: u64 = transaction
        .query_opt(
            "SELECT (json::jsonb->>'version')::bigint
             FROM workspace_meta WHERE id = 1 FOR UPDATE",
            &[],
        )
        .map_err(io::Error::other)?
        .map(|row| u64::try_from(row.get::<_, Option<i64>>(0).unwrap_or(0)).unwrap_or(0))
        .unwrap_or(0);
    let collaboration_revision: u64 = transaction
        .query_opt(
            "SELECT (json::jsonb->>'version')::bigint
             FROM collab WHERE id = 1 FOR UPDATE",
            &[],
        )
        .map_err(io::Error::other)?
        .map(|row| u64::try_from(row.get::<_, Option<i64>>(0).unwrap_or(0)).unwrap_or(0))
        .unwrap_or(0);
    if workspace_revision != context.expected_workspace_revision
        || collaboration_revision != context.expected_collaboration_revision
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "stale cluster write context: expected revisions {}/{}, durable revisions are {}/{}",
                context.expected_workspace_revision,
                context.expected_collaboration_revision,
                workspace_revision,
                collaboration_revision
            ),
        ));
    }
    Ok(())
}

fn validate_cluster_write_commit(
    transaction: &mut Transaction<'_>,
    context: &ClusterWriteContext,
    workspace_id: &str,
) -> io::Result<()> {
    let row = transaction
        .query_opt(
            "SELECT owner, token, expires_at_ms
             FROM cluster_workspace_leases WHERE workspace_id = $1 FOR UPDATE",
            &[&workspace_id],
        )
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cluster write lease disappeared before commit",
            )
        })?;
    let owner: String = row.get(0);
    let token: String = row.get(1);
    let expires_at_ms = u64::try_from(row.get::<_, i64>(2)).unwrap_or(0);
    let now = crate::cluster::postgres::db_now_ms(transaction)?;
    if owner != context.node_id || token != context.lease_token || expires_at_ms <= now {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cluster write lease expired or was fenced before commit",
        ));
    }
    Ok(())
}

fn persist_cluster_documents_in_transaction(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    workspace: Option<&Workspace>,
    collab: &CollabState,
    publication: &ClusterPublication,
    outcome: Option<&ClusterMutationOutcome>,
    crdt: &ClusterCrdtChanges,
) -> io::Result<()> {
    persist_cluster_documents_in_transaction_scoped(
        transaction,
        workspace_id,
        workspace,
        collab,
        publication,
        outcome,
        crdt,
        &ClusterWriteScope::Full,
    )
}

#[allow(clippy::too_many_arguments)]
fn persist_cluster_documents_in_transaction_scoped(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    workspace: Option<&Workspace>,
    collab: &CollabState,
    publication: &ClusterPublication,
    outcome: Option<&ClusterMutationOutcome>,
    crdt: &ClusterCrdtChanges,
    scope: &ClusterWriteScope,
) -> io::Result<()> {
    if let Some(workspace) = workspace {
        write_meta(transaction, &WorkspaceMeta::from_workspace(workspace))?;
        match scope {
            ClusterWriteScope::Full => {
                write_all_pages(transaction, workspace)?;
                transaction
                    .execute(
                        "DELETE FROM cluster_crdt_documents
                         WHERE workspace_id = $1
                           AND page_id NOT IN (SELECT id FROM workspace_pages)",
                        &[&workspace_id],
                    )
                    .map_err(io::Error::other)?;
            }
            ClusterWriteScope::MetadataOnly => {}
            ClusterWriteScope::Page(page_id) => {
                write_page_scoped(transaction, workspace, page_id)?;
            }
            ClusterWriteScope::Block { page_id, block_id } => {
                write_block_scoped(transaction, workspace, page_id, block_id)?;
            }
            ClusterWriteScope::Pages { changed, removed } => {
                for page_id in removed {
                    transaction
                        .execute(
                            "DELETE FROM workspace_blocks WHERE page_id = $1",
                            &[&page_id],
                        )
                        .map_err(io::Error::other)?;
                    transaction
                        .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
                        .map_err(io::Error::other)?;
                    transaction
                        .execute(
                            "DELETE FROM cluster_crdt_documents
                             WHERE workspace_id = $1 AND page_id = $2",
                            &[&workspace_id, &page_id],
                        )
                        .map_err(io::Error::other)?;
                }
                for page_id in changed {
                    write_page_scoped(transaction, workspace, page_id)?;
                }
            }
        }
    }
    apply_postgres_crdt_changes(transaction, workspace_id, crdt)?;
    write_collab(transaction, collab)?;
    let event = serde_json::to_string(&publication.event).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &publication.id, &event],
        )
        .map_err(io::Error::other)?;
    if let Some(outcome) = outcome {
        let json = serde_json::to_string(outcome).map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO cluster_mutations (workspace_id, member_id, mutation_id, outcome_json)
                 VALUES ($1, $2, $3, $4)",
                &[
                    &workspace_id,
                    &outcome.identity.member_id,
                    &outcome.identity.id,
                    &json,
                ],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn apply_postgres_crdt_changes(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    crdt: &ClusterCrdtChanges,
) -> io::Result<()> {
    for page_id in &crdt.removed {
        transaction
            .execute(
                "DELETE FROM cluster_crdt_documents WHERE workspace_id = $1 AND page_id = $2",
                &[&workspace_id, page_id],
            )
            .map_err(io::Error::other)?;
    }
    for (page_id, update) in &crdt.documents {
        transaction
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, page_id, update, &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

impl SnapshotStore for PostgresStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        write_all_pages(&mut transaction, workspace)?;
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        match workspace.pages.iter().position(|page| page.id == page_id) {
            Some(position) => {
                write_page(&mut transaction, &workspace.pages[position], position)?;
                transaction
                    .execute(
                        "DELETE FROM workspace_blocks WHERE page_id = $1",
                        &[&page_id],
                    )
                    .map_err(io::Error::other)?;
                write_blocks_recursive(
                    &mut transaction,
                    page_id,
                    None,
                    &workspace.pages[position].blocks,
                )?;
            }
            None => {
                transaction
                    .execute(
                        "DELETE FROM workspace_blocks WHERE page_id = $1",
                        &[&page_id],
                    )
                    .map_err(io::Error::other)?;
                transaction
                    .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
                    .map_err(io::Error::other)?;
            }
        }
        refresh_positions(&mut transaction, workspace)?;
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        let Some(position) = workspace.pages.iter().position(|page| page.id == page_id) else {
            transaction.commit().map_err(io::Error::other)?;
            return Ok(());
        };
        write_page(&mut transaction, &workspace.pages[position], position)?;
        match find_block_slot(&workspace.pages[position].blocks, block_id, None) {
            Some((parent_id, block_position, block)) => {
                write_block_row(
                    &mut transaction,
                    page_id,
                    parent_id.as_deref(),
                    block_position,
                    block,
                )?;
            }
            None => delete_block_subtree(&mut transaction, page_id, block_id)?,
        }
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }
}

impl AuthStore for PostgresStore {
    fn member_sessions(&self, member_id: &str) -> io::Result<Vec<Session>> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query(
                "SELECT token_hash, created_at, expires_at FROM sessions WHERE member_id = $1",
                &[&member_id],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| Session {
                token_hash: row.get(0),
                member_id: member_id.to_string(),
                created_at: row.get(1),
                expires_at: row.get(2),
            })
            .collect())
    }

    fn delete_account(&self, member_id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM sessions WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM accounts WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn find_account(&self, email: &str) -> io::Result<Option<Account>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT id, member_id, email, password_hash, created_at
                 FROM accounts WHERE email = $1",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| Account {
            id: row.get(0),
            member_id: row.get(1),
            email: row.get(2),
            password_hash: row.get(3),
            created_at: row.get(4),
        }))
    }

    fn upsert_account(&self, account: &Account) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO accounts (id, member_id, email, password_hash, created_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (id) DO UPDATE SET
                     member_id = EXCLUDED.member_id,
                     email = EXCLUDED.email,
                     password_hash = EXCLUDED.password_hash,
                     created_at = EXCLUDED.created_at",
                &[
                    &account.id,
                    &account.member_id,
                    &account.email,
                    &account.password_hash,
                    &account.created_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn save_session(&self, session: &Session) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO sessions (token_hash, member_id, created_at, expires_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (token_hash) DO UPDATE SET
                     member_id = EXCLUDED.member_id,
                     created_at = EXCLUDED.created_at,
                     expires_at = EXCLUDED.expires_at",
                &[
                    &session.token_hash,
                    &session.member_id,
                    &session.created_at,
                    &session.expires_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT token_hash, member_id, created_at, expires_at
                 FROM sessions WHERE token_hash = $1",
                &[&token_hash],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| Session {
            token_hash: row.get(0),
            member_id: row.get(1),
            created_at: row.get(2),
            expires_at: row.get(3),
        }))
    }

    fn delete_session(&self, token_hash: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE token_hash = $1", &[&token_hash])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn delete_member_sessions(&self, member_id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE member_id = $1", &[&member_id])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn prune_sessions(&self, now: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute("DELETE FROM sessions WHERE expires_at < $1", &[&now])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn save_email_token(&self, token: &EmailToken) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO email_tokens
                    (token_hash, email, purpose, created_at, expires_at, consumed_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (token_hash) DO UPDATE SET
                    email = EXCLUDED.email,
                    purpose = EXCLUDED.purpose,
                    created_at = EXCLUDED.created_at,
                    expires_at = EXCLUDED.expires_at,
                    consumed_at = EXCLUDED.consumed_at",
                &[
                    &token.token_hash,
                    &token.email,
                    &token.purpose.as_str(),
                    &token.created_at,
                    &token.expires_at,
                    &token.consumed_at,
                ],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn consume_email_token(
        &self,
        token_hash: &str,
        purpose: EmailTokenPurpose,
        now: &str,
    ) -> io::Result<Option<EmailToken>> {
        let mut client = self.pool.checkout()?;
        let changed = client
            .execute(
                "UPDATE email_tokens SET consumed_at = $1
                 WHERE token_hash = $2 AND purpose = $3
                   AND consumed_at IS NULL AND expires_at > $1",
                &[&now, &token_hash, &purpose.as_str()],
            )
            .map_err(io::Error::other)?;
        if changed == 0 {
            return Ok(None);
        }
        let row = client
            .query_opt(
                "SELECT token_hash, email, purpose, created_at, expires_at, consumed_at
                 FROM email_tokens WHERE token_hash = $1",
                &[&token_hash],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| {
            let purpose_text: String = row.get(2);
            EmailToken {
                token_hash: row.get(0),
                email: row.get(1),
                purpose: EmailTokenPurpose::parse(&purpose_text)
                    .unwrap_or(EmailTokenPurpose::VerifyEmail),
                created_at: row.get(3),
                expires_at: row.get(4),
                consumed_at: row.get(5),
            }
        }))
    }

    fn prune_email_tokens(&self, now: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM email_tokens WHERE expires_at <= $1 OR consumed_at IS NOT NULL",
                &[&now],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn email_verified(&self, email: &str) -> io::Result<bool> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM email_verified WHERE lower(email) = lower($1))",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(row.get::<_, bool>(0))
    }

    fn set_email_verified(&self, email: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO email_verified (email) VALUES (lower($1))
                 ON CONFLICT (email) DO NOTHING",
                &[&email],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }
}

fn write_meta(transaction: &mut Transaction<'_>, meta: &WorkspaceMeta) -> io::Result<()> {
    let json = serde_json::to_string(meta).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_meta (id, json, updated_at) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET json = EXCLUDED.json, updated_at = EXCLUDED.updated_at",
            &[&json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

fn write_page(transaction: &mut Transaction<'_>, page: &Page, position: usize) -> io::Result<()> {
    let mut stored = page.clone();
    stored.blocks.clear();
    let json = serde_json::to_string(&stored).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_pages (id, position, json, updated_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&page.id, &(position as i64), &json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

fn stored_page_json(page: &Page) -> io::Result<String> {
    let mut stored = page.clone();
    stored.blocks.clear();
    serde_json::to_string(&stored).map_err(io::Error::other)
}

fn stored_block_json(block: &Block) -> io::Result<String> {
    let mut stored = block.clone();
    stored.children.clear();
    serde_json::to_string(&stored).map_err(io::Error::other)
}

fn collect_desired_blocks(
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    out: &mut Vec<(String, String, Option<String>, i64, String)>,
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        out.push((
            block.id.clone(),
            page_id.to_string(),
            parent_id.map(str::to_string),
            position as i64,
            stored_block_json(block)?,
        ));
        collect_desired_blocks(page_id, Some(block.id.as_str()), &block.children, out)?;
    }
    Ok(())
}

/// Write only changed rows. Explicit workspace replacement, imports and
/// ordinary mutations all use this path, so unchanged pages/blocks are not
/// deleted and reinserted.
fn write_all_pages(transaction: &mut Transaction<'_>, workspace: &Workspace) -> io::Result<()> {
    let existing_pages: HashMap<String, (i64, String)> = transaction
        .query("SELECT id, position, json FROM workspace_pages", &[])
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (row.get::<_, i64>(1), row.get::<_, String>(2)),
            )
        })
        .collect();
    let mut existing_pages = existing_pages;
    let existing_blocks: HashMap<String, (String, Option<String>, i64, String)> = transaction
        .query(
            "SELECT id, page_id, parent_id, position, json FROM workspace_blocks",
            &[],
        )
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (
                    row.get::<_, String>(1),
                    row.get::<_, Option<String>>(2),
                    row.get::<_, i64>(3),
                    row.get::<_, String>(4),
                ),
            )
        })
        .collect();
    let mut existing_blocks = existing_blocks;

    let mut desired_pages = Vec::with_capacity(workspace.pages.len());
    let mut desired_blocks = Vec::new();
    for (position, page) in workspace.pages.iter().enumerate() {
        desired_pages.push((page.id.clone(), position as i64, stored_page_json(page)?));
        collect_desired_blocks(&page.id, None, &page.blocks, &mut desired_blocks)?;
    }

    for (index, (id, position, json)) in desired_pages.iter().enumerate() {
        let unchanged = existing_pages
            .remove(id)
            .is_some_and(|(old_position, old_json)| {
                old_position == *position && old_json == json.as_str()
            });
        if !unchanged {
            write_page(transaction, &workspace.pages[index], index)?;
        }
    }
    for (id, page_id, parent_id, position, json) in desired_blocks {
        let unchanged = existing_blocks.remove(&id).is_some_and(
            |(old_page, old_parent, old_position, old_json)| {
                old_page == page_id
                    && old_parent == parent_id
                    && old_position == position
                    && old_json == json.as_str()
            },
        );
        if !unchanged {
            upsert_block_row(
                transaction,
                &id,
                &page_id,
                parent_id.as_deref(),
                position,
                &json,
            )?;
        }
    }
    for (id, _) in existing_pages {
        transaction
            .execute("DELETE FROM workspace_pages WHERE id = $1", &[&id])
            .map_err(io::Error::other)?;
    }
    for (id, _) in existing_blocks {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&id])
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// Upsert one pre-serialized block row (without child payload).
fn upsert_block_row(
    transaction: &mut Transaction<'_>,
    id: &str,
    page_id: &str,
    parent_id: Option<&str>,
    position: i64,
    json: &str,
) -> io::Result<()> {
    transaction
        .execute(
            "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
                 page_id = EXCLUDED.page_id,
                 parent_id = EXCLUDED.parent_id,
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&id, &page_id, &parent_id, &position, &json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

/// Write one page and its block tree, reading and updating only that page's
/// rows. Ordinary page edits use this path (spec 496) instead of scanning and
/// serializing the entire workspace.
fn write_page_scoped(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    page_id: &str,
) -> io::Result<()> {
    let Some(index) = workspace.pages.iter().position(|page| page.id == page_id) else {
        transaction
            .execute(
                "DELETE FROM workspace_blocks WHERE page_id = $1",
                &[&page_id],
            )
            .map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
            .map_err(io::Error::other)?;
        return Ok(());
    };
    let page = &workspace.pages[index];
    let desired_page = stored_page_json(page)?;
    let existing_page = transaction
        .query_opt(
            "SELECT position, json FROM workspace_pages WHERE id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?;
    let page_unchanged = existing_page.is_some_and(|row| {
        row.get::<_, i64>(0) == index as i64 && row.get::<_, String>(1) == desired_page
    });
    if !page_unchanged {
        write_page(transaction, page, index)?;
    }

    let mut desired = Vec::new();
    collect_desired_blocks(page_id, None, &page.blocks, &mut desired)?;
    let mut existing: HashMap<String, (Option<String>, i64, String)> = transaction
        .query(
            "SELECT id, parent_id, position, json FROM workspace_blocks WHERE page_id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (
                    row.get::<_, Option<String>>(1),
                    row.get::<_, i64>(2),
                    row.get::<_, String>(3),
                ),
            )
        })
        .collect();
    for (id, page_id, parent_id, position, json) in desired {
        let unchanged = existing
            .remove(&id)
            .is_some_and(|(old_parent, old_position, old_json)| {
                old_parent == parent_id && old_position == position && old_json == json
            });
        if !unchanged {
            upsert_block_row(
                transaction,
                &id,
                &page_id,
                parent_id.as_deref(),
                position,
                &json,
            )?;
        }
    }
    for (id, _) in existing {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&id])
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// Write only the owning page (when changed) and one block row or subtree.
fn write_block_scoped(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    page_id: &str,
    block_id: &str,
) -> io::Result<()> {
    let Some(index) = workspace.pages.iter().position(|page| page.id == page_id) else {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&block_id])
            .map_err(io::Error::other)?;
        return Ok(());
    };
    let page = &workspace.pages[index];
    let desired_page = stored_page_json(page)?;
    let existing_page = transaction
        .query_opt(
            "SELECT position, json FROM workspace_pages WHERE id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?;
    let page_unchanged = existing_page.is_some_and(|row| {
        row.get::<_, i64>(0) == index as i64 && row.get::<_, String>(1) == desired_page
    });
    if !page_unchanged {
        write_page(transaction, page, index)?;
    }
    let Some((parent_id, position, block)) = find_block_slot(&page.blocks, block_id, None) else {
        delete_block_subtree(transaction, page_id, block_id)?;
        return Ok(());
    };
    let json = stored_block_json(block)?;
    let existing = transaction
        .query_opt(
            "SELECT page_id, parent_id, position, json
             FROM workspace_blocks WHERE id = $1",
            &[&block_id],
        )
        .map_err(io::Error::other)?;
    let unchanged = existing.is_some_and(|row| {
        row.get::<_, String>(0) == page_id
            && row.get::<_, Option<String>>(1) == parent_id
            && row.get::<_, i64>(2) == position as i64
            && row.get::<_, String>(3) == json
    });
    if !unchanged {
        upsert_block_row(
            transaction,
            block_id,
            page_id,
            parent_id.as_deref(),
            position as i64,
            &json,
        )?;
    }
    Ok(())
}

fn refresh_positions(transaction: &mut Transaction<'_>, workspace: &Workspace) -> io::Result<()> {
    for (position, page) in workspace.pages.iter().enumerate() {
        transaction
            .execute(
                "UPDATE workspace_pages SET position = $1 WHERE id = $2",
                &[&(position as i64), &page.id],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn write_blocks_recursive(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        write_block_row(transaction, page_id, parent_id, position, block)?;
        write_blocks_recursive(
            transaction,
            page_id,
            Some(block.id.as_str()),
            &block.children,
        )?;
    }
    Ok(())
}

fn write_block_row(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    position: usize,
    block: &Block,
) -> io::Result<()> {
    let mut stored = block.clone();
    stored.children.clear();
    let json = serde_json::to_string(&stored).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
                 page_id = EXCLUDED.page_id,
                 parent_id = EXCLUDED.parent_id,
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[
                &block.id,
                &page_id,
                &parent_id,
                &(position as i64),
                &json,
                &now_iso(),
            ],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

fn write_collab(transaction: &mut Transaction<'_>, collab: &CollabState) -> io::Result<()> {
    // Serialize writers even when the singleton collaboration row is absent.
    transaction
        .batch_execute("LOCK TABLE collab IN SHARE ROW EXCLUSIVE MODE")
        .map_err(io::Error::other)?;
    let legacy_versions = match transaction
        .query_opt("SELECT json FROM collab WHERE id = 1", &[])
        .map_err(io::Error::other)?
    {
        Some(row) => {
            let json: String = row.get(0);
            serde_json::from_str::<StoredHistory>(&json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
                .versions
        }
        None => Vec::new(),
    };
    let existing_rows = transaction
        .query(
            "SELECT page_id, version, title, actor, updated_at, snapshot
             FROM collab_versions",
            &[],
        )
        .map_err(io::Error::other)?;
    let mut existing = std::collections::HashMap::new();
    for row in existing_rows {
        let version: i64 = row.get(1);
        let snapshot_json: String = row.get(5);
        let snapshot: crate::collab::PageSnapshot =
            serde_json::from_value(serde_json::Value::String(snapshot_json))
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let revision = crate::collab::PageVersion {
            page_id: row.get(0),
            version: version as u64,
            title: row.get(2),
            actor: row.get(3),
            updated_at: row.get(4),
            snapshot: std::sync::Arc::new(snapshot),
        };
        existing.insert((revision.page_id.clone(), revision.version), revision);
    }
    let previous: Vec<crate::collab::PageVersion> = if existing.is_empty() {
        legacy_versions
    } else {
        existing.values().cloned().collect()
    };
    crate::store::validate_history(&previous, &collab.versions)?;

    let mut metadata = collab.clone();
    metadata.versions.clear();
    let json = serde_json::to_string(&metadata).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO collab (id, json, updated_at) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET json = EXCLUDED.json, updated_at = EXCLUDED.updated_at",
            &[&json, &now_iso()],
        )
        .map_err(io::Error::other)?;

    let incoming: std::collections::HashSet<(&str, u64)> = collab
        .versions
        .iter()
        .map(|revision| (revision.page_id.as_str(), revision.version))
        .collect();
    for (key, revision) in &existing {
        if !incoming.contains(&(key.0.as_str(), key.1)) {
            transaction
                .execute(
                    "DELETE FROM collab_versions WHERE page_id = $1 AND version = $2",
                    &[&key.0, &(key.1 as i64)],
                )
                .map_err(io::Error::other)?;
            let _ = revision;
        }
    }
    for revision in &collab.versions {
        if existing.contains_key(&(revision.page_id.clone(), revision.version)) {
            continue;
        }
        let snapshot = revision
            .snapshot
            .encoded()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.message()))?;
        transaction
            .execute(
                "INSERT INTO collab_versions
                    (page_id, version, title, actor, updated_at, snapshot)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (page_id, version) DO NOTHING",
                &[
                    &revision.page_id,
                    &(revision.version as i64),
                    &revision.title,
                    &revision.actor,
                    &revision.updated_at,
                    &snapshot,
                ],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn read_workspace<C: postgres::GenericClient>(client: &mut C) -> io::Result<Option<Workspace>> {
    let row = client
        .query_opt("SELECT json FROM workspace_meta WHERE id = 1", &[])
        .map_err(io::Error::other)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let meta_json: String = row.get(0);
    let meta: WorkspaceMeta = serde_json::from_str(&meta_json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut pages = read_pages(client)?;
    let mut blocks = read_blocks(client)?;
    for page in &mut pages {
        attach_blocks(page, blocks.remove(&page.id).unwrap_or_default());
    }
    Ok(Some(meta.into_workspace(pages)))
}

fn read_collab<C: postgres::GenericClient>(client: &mut C) -> io::Result<Option<CollabState>> {
    let row = client
        .query_opt("SELECT json FROM collab WHERE id = 1", &[])
        .map_err(io::Error::other)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let json: String = row.get(0);
    let mut collab: CollabState = serde_json::from_str(&json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let rows = client
        .query(
            "SELECT page_id, version, title, actor, updated_at, snapshot
             FROM collab_versions ORDER BY id",
            &[],
        )
        .map_err(io::Error::other)?;
    if !rows.is_empty() {
        let mut versions = Vec::with_capacity(rows.len());
        for row in rows {
            let version: i64 = row.get(1);
            let snapshot_json: String = row.get(5);
            let snapshot: crate::collab::PageSnapshot =
                serde_json::from_value(serde_json::Value::String(snapshot_json))
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            versions.push(crate::collab::PageVersion {
                page_id: row.get(0),
                version: version as u64,
                title: row.get(2),
                actor: row.get(3),
                updated_at: row.get(4),
                snapshot: std::sync::Arc::new(snapshot),
            });
        }
        collab.versions = versions;
    }
    Ok(Some(collab))
}

fn read_pages<C: postgres::GenericClient>(client: &mut C) -> io::Result<Vec<Page>> {
    let rows = client
        .query(
            "SELECT json FROM workspace_pages ORDER BY position, id",
            &[],
        )
        .map_err(io::Error::other)?;
    rows.into_iter()
        .map(|row| {
            let json: String = row.get(0);
            serde_json::from_str(&json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        })
        .collect()
}

struct StoredBlock {
    parent_id: Option<String>,
    position: i64,
    block: Block,
}

fn read_blocks<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<HashMap<String, Vec<StoredBlock>>> {
    let rows = client
        .query(
            "SELECT page_id, parent_id, position, json FROM workspace_blocks
             ORDER BY page_id, position, id",
            &[],
        )
        .map_err(io::Error::other)?;
    let mut by_page: HashMap<String, Vec<StoredBlock>> = HashMap::new();
    for row in rows {
        let page_id: String = row.get(0);
        let parent_id: Option<String> = row.get(1);
        let position: i64 = row.get(2);
        let json: String = row.get(3);
        let block: Block = serde_json::from_str(&json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        by_page.entry(page_id).or_default().push(StoredBlock {
            parent_id,
            position,
            block,
        });
    }
    Ok(by_page)
}

fn attach_blocks(page: &mut Page, rows: Vec<StoredBlock>) {
    let mut children: HashMap<Option<String>, Vec<(i64, Block)>> = HashMap::new();
    for row in rows {
        children
            .entry(row.parent_id)
            .or_default()
            .push((row.position, row.block));
    }
    let mut visited = HashSet::new();
    page.blocks = build_level(None, &mut children, &mut visited);
}

fn build_level(
    parent: Option<&str>,
    children: &mut HashMap<Option<String>, Vec<(i64, Block)>>,
    visited: &mut HashSet<String>,
) -> Vec<Block> {
    let mut level = children
        .remove(&parent.map(str::to_string))
        .unwrap_or_default();
    level.sort_by_key(|(position, _)| *position);
    level
        .into_iter()
        .filter_map(|(_, mut block)| {
            if !visited.insert(block.id.clone()) {
                return None;
            }
            block.children = build_level(Some(&block.id), children, visited);
            Some(block)
        })
        .collect()
}

fn find_block_slot<'a>(
    blocks: &'a [Block],
    id: &str,
    parent_id: Option<&str>,
) -> Option<(Option<String>, usize, &'a Block)> {
    for (position, block) in blocks.iter().enumerate() {
        if block.id == id {
            return Some((parent_id.map(str::to_string), position, block));
        }
        if let Some(found) = find_block_slot(&block.children, id, Some(block.id.as_str())) {
            return Some(found);
        }
    }
    None
}

fn delete_block_subtree(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    block_id: &str,
) -> io::Result<()> {
    let mut stack = vec![block_id.to_string()];
    while let Some(id) = stack.pop() {
        let rows = transaction
            .query(
                "SELECT id FROM workspace_blocks WHERE page_id = $1 AND parent_id = $2",
                &[&page_id, &id],
            )
            .map_err(io::Error::other)?;
        stack.extend(rows.into_iter().map(|row| row.get::<_, String>(0)));
        transaction
            .execute(
                "DELETE FROM workspace_blocks WHERE page_id = $1 AND id = $2",
                &[&page_id, &id],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}
