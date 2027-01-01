# Persistence integrity

This document describes how the server commits workspace and collaboration
state, what happens after a failed write, and how to back up and restore a
self-hosted SQLite deployment.

## 1. Two documents, one commit

The workspace snapshot and the collaboration snapshot are separate documents:

- workspace: pages, blocks, databases, views, settings;
- collaboration: members, shares, sync log, versions, webhook state.

`WorkspaceServer::persist` prefers an atomic `SnapshotStore` when one is
installed. `SqliteStore::persist_snapshots` serializes both documents and
writes them inside one SQLite transaction. Either both rows change or neither
does.

The SQLite server builder installs the same `SqliteStore` as the workspace
store, collaboration store, auth store, shared rate-limit store and atomic
snapshot store.

Clustered REST and CRDT document operations require synchronous persistence
with an atomic snapshot adapter. A successful document commit establishes the
accepted revision, and the revision coordinator mirrors it separately. See
[ADR-024](../adr/adr-024-authoritative-mutation-and-delivery.md).

Document changes and collaboration invalidations enqueue a publication in the
same SQLite or PostgreSQL transaction. An acknowledged publication may be
retried if removing the record fails. While the bus retains the publication
identity, retry returns its existing sequence. Accepted mutation outcomes join
the same transaction when the operation has an identity. SQLite restores
support schema versions 1 through 3. Opening an earlier database adds missing
cluster tables through the normal migrations.

## 2. Failure behavior

- Synchronous writes return storage errors directly. A background page or block
  write acknowledges queue admission and reports durability through a flush.
- `WorkspaceServer::reload_after_failure` reloads the durable snapshots when
  the adapters implement `load` (SQLite and JSON do).
- The in-memory workspace/collaboration state is restored from the last
  durable snapshot instead of staying ahead of the store.
- CRDT projection failures also reload and reset the page document.

The JSON adapters write each document through a temporary file and rename. If
the platform cannot replace an existing file, the previous document is moved to
a sibling `.bak` file until the new one is in place; the live file is never
overwritten with `fs::copy`. A corrupt or unreadable document is preserved and
the load returns an error instead of seeding a new workspace over it. JSON
files cannot commit two documents atomically; JSON mode is a local
single-process mode. Use SQLite for multi-user or remote deployments.

The multi-process crash test releases independently started SQLite writers in
shared rounds after both have loaded the workspace. It captures child exits,
last completed phases and persistence errors. After interruption it reopens
SQLite, checks database integrity and verifies that the saved revision and
page title belong to one acknowledged writer (spec-425).

### Backup consistency and upload storage (spec 600)

Upload bytes are written to a temporary file, flushed with `sync_all`, renamed
into place and the containing directory is synced before the database records
the upload as `Uploaded`. Completed upload files are immutable. The
`--backup-workspace` operation takes a shared lock on the upload storage while
it creates the SQLite snapshot (`VACUUM INTO`) and copies the uploads referenced
by that snapshot; physical upload deletion (expired pending upload or
unreferenced GC) takes the exclusive lock. Deletion therefore waits for an
in-progress backup and backup waits for a deletion, while ordinary workspace
edits continue. The lock path defaults to `.ion-backup.lock` beside the upload
directory or `ION_OF_NOTES_BACKUP_LOCK_FILE` when the data mount is read-only
(the production Compose profile uses a dedicated writable lock volume). A
missing or changed upload fails the backup before `COMMITTED` is published.

### 2.1 Local background writes (spec-183)

The default desktop profile uses SQLite (`ion-of-notes.sqlite3`) with the same
ordered background persistence worker and atomic `SnapshotStore` path as the
server. SQLite schema v6 adds `desktop_catalog` (active id and workspace order)
and `desktop_workspace_snapshots` (inactive workspace JSON); the active
workspace lives in the normalized workspace tables. A fresh database is seeded
directly with the neutral workspace; there is no legacy desktop JSON profile
importer, and unrelated JSON files are never touched. If opening fails, a
newly created database and its `-wal`/`-shm` sidecars are removed, while a
pre-existing database or path is preserved. Explicit JSON-path constructors
remain available for tests and compatible embedding.

The desktop app enables one bounded background persistence worker for its
local in-process transport. Closing while a debounced edit is still in memory
forces the edit to be submitted immediately and waits for the durable
acknowledgment (`spec-340`). Page and block mutations wait for admission when
the queue is full. The worker writes accepted jobs in order and drains the
queue on shutdown. Queued snapshots own their revision while sharing page
data, the derived block lookup and immutable version JSON bodies. Edits copy
shared page data on mutation. Full snapshot commits also use the worker
and wait for the write result. Collaboration-only saves share the queue and wait for their
result. They leave workspace revision and recovery status unchanged. A flush confirms the last durable workspace revision ahead of
the barrier. No revision is returned before the worker confirms a write.
The deadline covers admission and acknowledgment. A stopped worker, an
expired deadline, or a storage failure returns an error. Storage failures
are logged and counted. A successful full snapshot restores durability
confirmation after a background write failure. The desktop tracks these
acknowledgments while running. Retry save queues an ordered full snapshot
and waits for confirmation without requiring another edit. Production server builds
keep synchronous persistence.

Collaboration state follows the same rule as the workspace: only a missing file
is seeded. A corrupt, unreadable or permission-denied `collab.json` makes
`load_collab_or_seed` return the error and leaves the bytes untouched, and
`WorkspaceServer::with_paths` fails closed instead of starting with empty
members/shares.

### Desktop startup recovery

The catalog identifies the selected local workspace. During startup, the
desktop compares its cached snapshot with the workspace file. A newer file
for the same workspace supplies the active content and refreshes the in-memory
catalog. Ordinary page patches leave the on-disk catalog untouched. The version
comparison applies only to matching workspace IDs.
An unreadable workspace file stops persistent startup and is preserved.

Before replacing the active document with a different workspace, the
desktop saves the departing workspace's current content in the catalog and
keeps it selected. An interruption before the new selection is published
reopens that checkpoint. A completed transition publishes the target only
after accepting it through the server. If the catalog cannot be saved, the desktop requests
restoration of the previous snapshot and surfaces the outcome. This compensates
for reported write errors across the two JSON files. The startup recovery rule
still applies after a process interruption.

### Webhook outbox

Webhook deliveries are part of the collaboration document. The outbox is
considered durable only after a successful persist. When a persist fails, the
worker stops sending (`prepare_webhook_deliveries` returns no jobs) until a
later persist succeeds, so a delivery is never sent before the server could
replay it. Retention removes delivered or dead-lettered records only; if the
outbox is full of pending records, new deliveries are refused and the events
stay queued (bounded at `MAX_WEBHOOK_QUEUE`) instead of dropping a pending
delivery. Delivery is therefore at-least-once.

## 3. SQLite schema posture

The SQLite adapter stores workspace metadata in `workspace_meta`, pages in
`workspace_pages`, blocks in `workspace_blocks`, collaboration state in
`collab`, page history revisions in `collab_versions`, desktop catalog metadata
in `desktop_catalog`, inactive desktop workspaces in
`desktop_workspace_snapshots`, and accounts/sessions/API tokens/rate limits in
their own tables (current schema v6). WAL mode, foreign keys and a busy timeout
are enabled; the connection is guarded by a process mutex.

- Page rows carry metadata only; block rows carry `page_id`, `parent_id`,
  `position` and the block JSON without children.
- A single-block PATCH/DELETE writes one block row, the page row and the
  collaboration row in one transaction.
- Full snapshots and page/children writes replace the affected block rows.
- Opening an older database splits page JSON blocks into rows once.
- Collaboration history revisions live in `collab_versions`; only new or
  pruned rows change on a write, and legacy JSON versions migrate on the next
  persist (spec-285, spec-286).

Large workspace metadata (databases, data sources, views, comments and uploads)
is still one JSON document; measure before normalizing it further.

## 4. Backup and restore runbook

### Backup

The Compose backup profile uses SQLite's online backup API. For a manual
backup with the server stopped:

```sh
sqlite3 data/ion-of-notes.sqlite3 ".backup 'backup/ion-of-notes-$(date +%Y%m%d).sqlite3'"
```

For a live server, use the Compose backup service or SQLite `.backup`; do not
copy the database file while WAL writes are in flight.

### Restore drill

1. Stop the server.
2. Copy the backup to a scratch path.
3. Open it with `sqlite3` and run `PRAGMA integrity_check;`.
4. Load both documents through the server (`GET /api/v2/workspace` with an
   owner session) and confirm the page count and the collaboration members.
5. Replace the live database only after the scratch restore is verified.
6. Start the server and check `/health`, `/ready` and one authenticated page
   read.

A backup that has never been restored is not a verified backup. Run the drill
with `ion-of-notes-server --restore <backup.sqlite3> <fresh-path.sqlite3>`
(the command checks `PRAGMA integrity_check` and refuses overwrites), then
start a server on the restored copy and confirm login, pages and version
history. The end-to-end Docker rehearsal is
`pwsh -File scripts/powershell/smoke-backup-restore.ps1` (or the `.sh` counterpart in
CI); failures leave the original data directory and volumes untouched.
on a schedule and record the date.

### Complete workspace bundle and authenticity boundary

`ion-of-notes-server --backup-workspace <database.sqlite3> <uploads-dir> <fresh-bundle-dir>`
writes the SQLite snapshot, every completed upload body and `manifest.json`
with SHA-256/size integrity records into a private staging directory. Each
file is synced before publication, the upload and staging directories are
synced on Unix, and a real `COMMITTED` completion marker is written last (also
synced) before the entries are renamed into the fresh destination in order
`database.sqlite3`, `uploads`, `manifest.json`, `COMMITTED`. Publication then
syncs the destination and parent directory. Staging and destination directories
use mode `0700` on Unix and a current-user-only Windows DACL; bundle files use
`0600` and the same owner-only DACL.

`--restore-workspace <bundle-dir> <fresh-data-dir>` validates the `COMMITTED`
completion marker before trusting the manifest and aborts clearly when the
marker is missing or invalid (an interrupted or partial publication). It
verifies the database integrity, schema/revision, upload inventory and every
file hash, stages privately and publishes only into a fresh destination.

Recovery after an interrupted publication: the source backup operation left
either a `.ion-workspace-*` staging directory beside the destination or a
destination directory without a valid `COMMITTED` marker. Do not serve or
restore that partial destination; remove the incomplete destination and any
abandoned `.ion-workspace-*` staging directory only after confirming the
source database/uploads or a completed bundle are intact, then run the backup
or restore again into a fresh path. Restore never overwrites or silently
cleans an existing destination (it reports an existing-target error and leaves
its files untouched for explicit operator recovery).

**Authenticity boundary:** `manifest.json` hashes and the completion marker
are integrity-only checks against accidental corruption, truncation or an
interrupted publication. They are not authenticated: an attacker who can write
to the bundle can recompute hashes and recreate the marker. Signing or a
message authentication code (MAC) over the manifest/bundle is explicitly out
of scope (no key management custody or signature verification is implemented).
Store bundles on access-controlled media and transfer them over authenticated,
encrypted channels.

## 5. Operational notes

- Keep the database on a private volume; the production Compose stack uses the
  `ion-data` volume.
- The database contains password hashes and session hashes; treat it as a
  secret.
- The rate-limit table is shared by instances using the same file; SQLite is
  still a single-node store.
- A future PostgreSQL adapter should preserve the `SnapshotStore` transaction
  boundary and the `WorkspaceStore`/`CollabStore` ports.

## Versioned schema migrations (spec-365)

SQLite and PostgreSQL open through an ordered migration ledger (schema_migrations). Legacy databases created by the earlier idempotent CREATE TABLE IF NOT EXISTS schema are upgraded in place without data loss and marked version 1; concurrent startup serializes through an immediate SQLite transaction or a PostgreSQL advisory transaction lock. A database reporting a version newer than the binary supports fails closed. The CI adapter job runs the opt-in PostgreSQL and Redis integration tests against disposable service containers.


## Incremental JSON history (spec-370)

save_collab writes collaboration metadata with an empty ersions vector in the JSON file and stores each page revision in its own file under the sibling <name>.history directory, ordered by index.json. A save writes only new revision files, deletes files for pruned revisions, never rewrites unchanged files, validates immutable revisions/conflicts and migrates legacy inline versions on the first save. Corrupt or missing revision files are explicit InvalidData errors and are never silently replaced.


## R29 durable consistency guarantees (specs 0761–0775)

1. **Revision corresponds to content.** Every workspace version bump syncs a
   deterministic `revision_digest` (content + version); full replacements and
   explicit snapshots require both the current numeric revision and digest.
   A stale client cannot erase a confirmed peer edit merely by copying the
   latest revision number.
2. **Receipt corresponds to effect.** Desktop snapshot effect, collaboration
   state and durable mutation outcome commit/rollback in one `SnapshotStore`
   transaction. Async replay is served from that outcome; no separate
   idempotent response row is written for snapshots.
3. **Attachment identity corresponds to sent bytes.** A composite comment
   submission retains its original cache key, content digest and length;
   recovering an accepted upload never binds the old upload id to a changed
   local file, and pending-upload retries fail closed when bytes differ.
4. **Confirmed mutations recover projections without repeating effects.** A
   replayed client receipt keeps its pending intent until the current resource
   projection refresh succeeds; failures leave retryable identity, not a
   historical DTO success. The desktop central registry is bounded and
   session-scoped for uncertain comment submissions.

## Semantic restore verification (spec 0814)

Workspace bundle restore now performs read-only semantic checks before publishing: recomputes the revision digest when present, validates unique page IDs, parent/active-trash consistency, `ChildPage` marker targets, completed upload bodies and comment attachment references. A bundle whose database integrity matches its manifest but whose workspace semantics are inconsistent is rejected before destination publication.
