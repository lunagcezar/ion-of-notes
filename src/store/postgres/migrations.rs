//! Ordered PostgreSQL schema migrations and baseline DDL.

use crate::model::now_iso;
use postgres::Client;
use std::io;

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
pub(super) fn apply_postgres_migrations(client: &mut Client) -> io::Result<()> {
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
    let latest = 16i32;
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
    if current < 11 {
        transaction
            .batch_execute(
                "ALTER TABLE collab_versions
                    ADD COLUMN IF NOT EXISTS snapshot_sha256 TEXT;
                 UPDATE collab_versions
                 SET snapshot_sha256 =
                     encode(sha256(convert_to(snapshot, 'UTF8')), 'hex')
                 WHERE snapshot_sha256 IS NULL",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[
                    &11i32,
                    &"collaboration revision snapshot hashes",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    if current < 12 {
        transaction
            .batch_execute(
                "ALTER TABLE cluster_event_publications
                    ALTER COLUMN recorded_at_ms
                    SET DEFAULT (extract(epoch FROM clock_timestamp()) * 1000)::bigint;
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
                    &12i32,
                    &"publication identity timestamp default and repair",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    if current < 13 {
        // A previous-version node can still publish directly into
        // cluster_events after the new schema is installed. Registering the
        // identity from the event row preserves its original sequence even if
        // retention/eviction removes the event before the new node retries
        // (spec 508 / R15-04).
        transaction
            .batch_execute(
                "CREATE OR REPLACE FUNCTION cluster_event_publication_identity()
                 RETURNS trigger
                 LANGUAGE plpgsql AS $$
                 BEGIN
                     IF NEW.publication_id IS NOT NULL THEN
                         INSERT INTO cluster_event_publications
                            (workspace_id, publication_id, seq)
                         VALUES (NEW.workspace_id, NEW.publication_id, NEW.seq)
                         ON CONFLICT (workspace_id, publication_id) DO NOTHING;
                     END IF;
                     RETURN NEW;
                 END;
                 $$;
                 DROP TRIGGER IF EXISTS cluster_event_publication_identity ON cluster_events;
                 CREATE TRIGGER cluster_event_publication_identity
                 AFTER INSERT ON cluster_events
                 FOR EACH ROW EXECUTE FUNCTION cluster_event_publication_identity()",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[
                    &13i32,
                    &"legacy cluster publication identity trigger",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    if current < 14 {
        transaction
            .batch_execute(
                "CREATE INDEX IF NOT EXISTS cluster_event_publications_retention
                 ON cluster_event_publications (workspace_id, recorded_at_ms)",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&14i32, &"publication identity retention index", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 15 {
        // Old writers omit this column and receive the default; new writers
        // advance it on every renewal so cleanup identifies the exact
        // operation within a generation (spec 539 / R17-01).
        transaction
            .batch_execute(
                "ALTER TABLE cluster_worker_leases
                    ADD COLUMN IF NOT EXISTS renewal_revision BIGINT NOT NULL DEFAULT 0",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[&15i32, &"worker renewal operation identity", &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    if current < 16 {
        // Deferred token-specific workspace cleanup survives process restart
        // so uncertain compensation is not lost with in-process memory
        // (spec 556).
        transaction
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS cluster_deferred_ownership_cleanups (
                    workspace_id TEXT NOT NULL,
                    node_id TEXT NOT NULL,
                    token TEXT NOT NULL,
                    recorded_at_ms BIGINT NOT NULL,
                    PRIMARY KEY (workspace_id, token)
                );
                CREATE INDEX IF NOT EXISTS cluster_deferred_ownership_cleanups_recorded
                    ON cluster_deferred_ownership_cleanups (recorded_at_ms);",
            )
            .map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES ($1, $2, $3) ON CONFLICT (version) DO NOTHING",
                &[
                    &16i32,
                    &"durable deferred ownership cleanup queue",
                    &now_iso(),
                ],
            )
            .map_err(io::Error::other)?;
    }
    transaction.commit().map_err(io::Error::other)
}
