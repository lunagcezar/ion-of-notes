# Multi-node operations

**Deployment decision.** Use a single server for most self-hosted installs.
Multi-node self-hosted mode is implemented and verified by the container
rehearsal in section 7 (specs 472-473): PostgreSQL 16, Redis 7 and a shared
content path or PostgreSQL content table coordinate independent nodes. Keep
the database, Redis and shared content snapshot aligned in backups.

This guide records the supported deployment modes, the multi-node
coordination contract, recovery procedure and readiness limits. Read it with
`docs/adr-023-multi-node-consistency.md` and `docs/deployment.md`.

## 1. Supported modes

| Mode | `ION_OF_NOTES_DEPLOYMENT_MODE` | Database | Media | Realtime / workers | Node ID |
| --- | --- | --- | --- | --- | --- |
| Local desktop | `local-desktop` | JSON files, SQLite (or local profile) | Local files | In-process | optional |
| Single-node self-hosted | `single-node-self-hosted` | SQLite or PostgreSQL | Local files | In-process | optional |
| Multi-node self-hosted | `multi-node-self-hosted` | PostgreSQL (required) | Shared content store (required) | Shared distribution and worker ownership (required) | non-empty unique `ION_OF_NOTES_NODE_ID` |

The API server validates these combinations at startup. Unknown modes/values
and incomplete multi-node configurations fail with actionable errors; a
multi-node mode without explicit shared `ClusterWiring`, compiled PostgreSQL
and Redis adapters, a Redis URL or shared media/realtime/worker declarations
fails closed instead of silently using process-local coordination. In
`local-desktop` mode, an explicit SQLite declaration requires `--database`, an
explicit JSON declaration rejects `--database`, and the default
environment-only local mode keeps the historical JSON-without-flag /
SQLite-with-`--database` selection.

Relevant environment variables:

```sh
ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted
ION_OF_NOTES_NODE_ID=node-a
ION_OF_NOTES_DATABASE_BACKEND=postgres
ION_OF_NOTES_MEDIA_BACKEND=shared
ION_OF_NOTES_REALTIME_BACKEND=shared
ION_OF_NOTES_WORKER_BACKEND=shared
ION_OF_NOTES_POSTGRES_URL=postgres://user:pass@host/db
ION_OF_NOTES_REDIS_URL=redis://redis:6379
# Optional shared filesystem content mount; omit to use the PostgreSQL
# cluster_content_objects table instead.
ION_OF_NOTES_SHARED_CONTENT_DIR=/shared-content
# Optional workspace lease lifetime (1000-300000 ms, default 60000).
ION_OF_NOTES_CLUSTER_LEASE_TTL_MS=60000
```

Each node must have its own writable `ION_OF_NOTES_DATA_DIR` for local staging
and remembered-session files. `ION_OF_NOTES_SHARED_CONTENT_DIR` points at a
directory mounted from shared storage visible to every node.

## 2. Coordination contract

`app::serve` attaches `ClusterWiring` to each `WorkspaceServer` in
`multi-node-self-hosted` mode. Production shared adapters live in
`src/cluster/postgres.rs` on the same PostgreSQL pool as the authoritative
workspace, collaboration, session and CRDT document store. Deterministic
in-memory adapters remain in `src/cluster/` for the two-node integration
harness.

- `RevisionCoordinator`: a timed exclusive lease per workspace and a mirror
  of the durable workspace revision (`acquire`, `revision`, `commit`). REST
  and CRDT mutations reload shared state under the lease before dispatch.
  An atomic snapshot store accepts workspace and collaboration changes before
  the node advances the mirror. The next lease holder repairs a lagging mirror
  from durable state (ADR-024). PostgreSQL stores lease owner, token, expiry and
  mirrored revision in `cluster_workspace_leases`.
- Cluster mutation outcomes survive a node restart. Clustered v2 writers may
  supply a UUID key and retry the same request after an uncertain response.
  WebSocket CRDT retries use the same member, page and update bytes to find
  the previous outcome (spec-429).
- `ClusterWriteContext`: every clustered document/CRDT write carries the active
  lease token and expected workspace/collaboration revisions. PostgreSQL
  validates ownership and expected revisions inside the accepting transaction
  before commit, so an expired or superseded writer cannot persist documents,
  collaboration state, CRDT generations, mutation outcomes or publications
  (spec 475). Workspace and collaboration snapshots load in one repeatable-read
  transaction via `ClusterSnapshot`, and clustered state reloads both together
  (spec 476).
- `ContentStore`: workspace-scoped upload bodies (`put`, `get`, `len`,
  `delete`, `list`, bounded `read_range`). Multi-node mode uses either the
  PostgreSQL `cluster_content_objects` table or a shared directory configured
  with `ION_OF_NOTES_SHARED_CONTENT_DIR`; a node-local upload directory is not
  shared unless it is mounted on every node.
- `ClusterEventBus`: ordered `ClusterEvent`s (`Change`, `ChangeWithReseed`,
  `CrdtUpdate`, `Awareness`, `PresenceLeft`, `AccessChanged`, `AuthChanged`)
  with bounded resume and explicit reset when a cursor is too old. Document
  publications are committed in the shared document store and remain pending
  through a process restart. Cluster nodes drain them in insertion order. The
  event bus reuses the sequence for a publication ID it still retains.
  Ephemeral retry work remains in process memory. A consumer acknowledges an
  envelope after applying its effects. On failure it retries that envelope
  before processing later events. After a history gap, the reset remains
  pending until shared workspace and collaboration reload succeeds and the node
  sends `Resync`. Later events replay from the sequence saved when the gap was
  detected. Each pull applies up to 256 events and compares the applied
  sequence with the target observed in that page. The periodic consumer
  continues replay on its next tick. Requests that require a current projection
  return temporary unavailability when a pull reports outstanding work through
  that target. REST changes carry their exact generation replacement updates
  so a catching-up node applies CRDT transitions in event order before later
  `CrdtUpdate` events. Each initialized page has one authoritative complete Yrs
  document state in `cluster_crdt_documents`, committed with the workspace,
  collaboration, publication and outcome (ADR-025, spec 461). Local node
  documents are caches: missing documents load from shared storage or seed
  lazily under the workspace lease, replacement planning hydrates the
  authoritative previous document, remote events reload shared state, and reset
  recovery reloads the stored generation instead of independently rebuilding
  divergent histories. The local realtime hub is fed from the bus by the
  bridge. PostgreSQL stores sequences in `cluster_event_sequences` and retained
  envelopes in `cluster_events`.
- `WorkerCoordinator`: expiring generation-fenced job leases (`claim`, `renew`,
  `release`, `owner`) stored in `cluster_worker_leases`. The webhook worker
  claims `webhooks:<workspace>` before flushing/sending and renews before
  applying results; stale results are discarded. Weekly digest delivery claims
  a deterministic per-member/period lease and renews it before completion, and
  browser-push cleanup claims a per-subscription lease; digest, browser-push
  and webhook outbox mutations all run under the workspace lease with
  authoritative reload and event catch-up.
- Readiness: `/ready` probes the content backend, the cluster revision store
  and the shared Redis rate limiter through `validate_readiness`. PostgreSQL
  connections use bounded connect and TCP user timeouts; Redis connections use
  bounded read/write timeouts; the connection pool discards closed clients
  instead of reusing them after a database or Redis restart. Lease and worker
  expiry use the database clock and acquisition deadlines bound pool checkout
  and lock attempts. Worker generations persist across release, subscriptions
  surface history gaps as `ResetRequired`, and durable publication identities
  survive event retention eviction.

Schema migrations through v8 in `src/store/postgres.rs` create shared lease,
event and content tables plus durable publication identities and content-size
metadata.
Lease/worker expiry uses PostgreSQL clock time and the acquisition deadline
covers pool checkout and advisory-lock attempts; worker generations persist
across release. The schema version guard rejects databases newer than the
supported version.

## 3. Session, authorization and realtime consistency

Sessions live in the shared `AuthStore`. Logout, password reset, account
deletion and member-session revocation publish `AuthChanged`; each node clears
its local session/ticket caches and re-resolves in the shared store. Every
clustered request reloads shared workspace/collaboration state, so share and
role changes on node A apply to node B (removed page access returns 403).
WebSocket login pulls pending events and reloads state before accepting a
connection.

Browser realtime tickets are currently node-local; use sticky routing or
Authorization-header clients/reconnects until a shared ticket adapter is added.
An interrupted node can recover acknowledged edits from shared persistence; a
reconnecting WebSocket cursor replays from shared collaboration history.
Synchronous store calls from HTTP and WebSocket adapters run on blocking tasks
so the multi-node PostgreSQL client does not violate Tokio's runtime boundary.

## 4. Backup and restore with shared media

1. Quiesce writers across all nodes (stop the service or block ingress) before
   taking a backup.
2. Back up the authoritative database **and** the shared content store at the
   same snapshot boundary. SQLite `--backup-workspace` bundles database and
   upload bodies; PostgreSQL deployments must snapshot the database and shared
   object/file storage consistently (`pg_dump` plus a shared-content archive
   is exercised by the multi-node rehearsal).
3. Restore into fresh storage, run the application-aware verifier, and check
   that every completed upload referenced by the database exists with matching
   bytes in the restored content store.
4. Start one node, verify login, pages, versions, comments, images/videos and
   permissions, then start additional nodes with distinct `ION_OF_NOTES_NODE_ID`
   values and verify cross-node reads/writes and reconnection.
5. Take a second backup after a post-recovery edit and restart once more.

The offline SQLite bundle rehearsal (`scripts/smoke_backup_restore.py`,
spec-383) is operationally verified for single-node data. PostgreSQL plus
shared-content backup/restore and a second backup after a post-recovery edit
are operationally verified for two nodes by `scripts/smoke-multi-node.ps1`
(spec 473).

## 5. Failure handling

| Failure | Expected behavior |
| --- | --- |
| Node process exits | Other nodes continue; workspace lease released/expired; restarted node reloads shared state |
| Request arrives at stale node | Lease + shared-store reload prevents stale projection writes; snapshot reads sync clustered state |
| Event cursor older than retained log | `reset_required` forces shared-state reload/cache clear instead of silently missing events |
| Malformed cluster event | The node flags the sequence, reloads authoritative state, and sends `Resync` before applying later events |
| Worker stops mid-cycle | Lease expires; another node claims with higher generation; stale worker cannot renew/apply/release |
| Session revoked on node A | Auth invalidation event clears node B cache; shared-store lookup rejects token with 401 |
| Share/role changed on node A | Authorization uses reloaded shared collaboration state on node B |
| Content store unavailable | Upload/read fails explicitly; metadata writes roll back upload cleanup; `/ready` reflects the backend outage |
| Redis unavailable | `/ready` returns 503 until Redis recovers; requests use the existing conservative local contingency for rate counting without sharing workspace state |
| PostgreSQL unavailable | Requests fail with explicit 503 responses; do not fall back to local coordination; `/ready` returns 503 and recovers after restart |

## 6. Readiness status

| Level | Status | Evidence |
| --- | --- | --- |
| Designed | Complete | ADR-023, specs 401-408 |
| Implemented | Complete | `src/cluster/*`, `src/cluster/postgres.rs`, server wiring/bridge/worker fencing, startup composition |
| Integration verified | Complete | `tests/cluster.rs` deterministic two-node harness; `tests/multi_node_postgres.rs` real PostgreSQL adapters and two-node server flow |
| Runtime verified | Complete | `scripts/smoke-multi-node.ps1` (2026-12-21): independent containers, PostgreSQL 16.16, Redis 7.4.12, shared content volume, cross-node auth/pages/CRDT/media |
| Operationally verified | Complete | `scripts/smoke-multi-node.ps1` (2026-12-21): backup/restore with second backup, Redis/PostgreSQL/node outage recovery, malformed-event reset, rolling node replacement; cross-version v6→v7 rolling migration rehearsal passed with `scripts/smoke-rolling-migration.ps1` (spec 474) |

Residual verification limitations: Android physical-device, IME and
accessibility checks remain pending separately. The cross-version rehearsal
verified the PostgreSQL v6→v7 schema migration and mixed-version writes; the
older v6 image refuses to restart after v7 is applied, so the documented
migration order (section 8) replaces old nodes without restarting the previous
image against the migrated database.

## 7. Independent multi-node operational verification plan (spec 470)

The deterministic harness verifies coordination contracts with shared
in-memory adapters. Independent runtime verification uses concrete
multi-process adapters and is executed by `scripts/smoke-multi-node.ps1`
(spec 473) with separate containers, real PostgreSQL and Redis, distinct
`ION_OF_NOTES_NODE_ID` values and a shared content volume.

### 7.1 Preconditions and implemented adapters

The runtime supplies real shared adapters behind the existing ports:

- PostgreSQL 16+ as the authoritative document and collaboration store,
  including schema migrations through v6 (`cluster_crdt_documents`,
  `cluster_workspace_leases`, `cluster_worker_leases`,
  `cluster_event_sequences`, `cluster_events`, `cluster_content_objects`) and
  the durable `cluster_publications` / `cluster_mutations` transaction path.
- A PostgreSQL `RevisionCoordinator` with expiring workspace leases and a
  generation-fenced `WorkerCoordinator` (the in-memory adapters in
  `src/cluster/` remain integration fixtures).
- A PostgreSQL `ClusterEventBus` with retained sequence/resume and ordered
  durable publication delivery.
- A shared `ContentStore` backed by either the PostgreSQL content table or a
  shared directory mounted at `ION_OF_NOTES_SHARED_CONTENT_DIR`; the
  in-memory adapter is test-only and a non-mounted local path is not shared
  across nodes.
- Shared rate limiting through Redis (`ION_OF_NOTES_REDIS_URL` with the
  `redis` feature) and explicit node IDs.

`app::serve` wires these adapters when the `multi-node-self-hosted`
configuration resolves and fails closed when a prerequisite is missing.

### 7.2 Independent environment matrix

Each scenario runs two or three independent server processes/containers with
separate filesystem views, distinct `ION_OF_NOTES_NODE_ID` values, real
PostgreSQL and Redis services, and a shared content mount/object store.

| Scenario | Procedure | Required evidence |
| --- | --- | --- |
| Startup validation | Start each node with resolved shared backends; then try a node without wiring/shared media/Redis and require fail-closed startup | Startup logs, successful `/health` and `/ready`, explicit rejection output |
| Cross-node authentication | Login on node A, use the bearer on node B; revoke/logout on A and retry on B | Session denial on B after revocation, shared account row check |
| Page and collaboration writes | Create/edit page on A, read on B; invite/role/share/remove member on B and verify on A | Durable PostgreSQL rows, exact API responses on both nodes |
| Authoritative CRDT replacement | Seed document on B only, REST replacement on A without local document, collaborative edit on A, replay on B immediately and after pause, then edit on B and reload shared store | Exact single-copy text equal across A/B/reopened store; `cluster_crdt_documents` row matches; no duplicate text |
| Reset/restart recovery | Force event-bus reset or restart a node while events are pending; continue edits | Cursor/reset recovery logs, converged state, retained publication records drained |
| Worker ownership | Stop a worker holder mid-cycle; another node claims after lease expiry; verify stale result is fenced | Lease generation increase, singleton delivery, no duplicate webhook send |
| Bounded media range | Upload > few MiB video on A, request ranges on B while another request runs | HTTP 206 exact content, bounded content-store read evidence, lock-release timing |
| Backup and restore | Quiesce writers, snapshot PostgreSQL + shared content store at one boundary, restore into fresh independent storage, start nodes sequentially | Restored login, pages/history, media body bytes and cross-node edit; second backup after post-recovery edit |
| Failure injection | Stop PostgreSQL/Redis, kill a node, corrupt one malformed event, restore service | Explicit 503 responses/fail-closed behavior, no fallback to local state, recovery without data loss |
| Rolling upgrade rehearsal | Replace one node image/version at a time while keeping writers on a healthy node; verify compatibility checks | Zero lost acknowledged edits and documented migration order |

### 7.3 Evidence and gate discipline

Record for each scenario: commit/version, Rust version, container images and
PostgreSQL/Redis versions, node IDs, timestamps, commands, HTTP status/body
excerpts, database queries, content digests and cleanup. Runtime verification
requires successful independent process startup and basic cross-node read/write;
operational verification additionally requires backup/restore, interruption and
rolling-upgrade success. Local in-memory `tests/cluster.rs` results alone are
not a substitute.

### 7.4 Recorded rehearsal (2026-12-21)

`pwsh -File scripts/smoke-multi-node.ps1` passed with Docker Desktop, external
server image `ion-of-notes-server:multi-local`, PostgreSQL 16.16 and Redis
7.4.12. The run recorded `target/multi-node/summary.json` and node logs plus the
following scenario results:

| Scenario | Result |
| --- | --- |
| Missing node id / Redis URL / local media startup probes | Passed (exit 1 with specific validation error) |
| Two-node startup and `/ready` | Passed |
| Cross-node session, revocation, page create/edit/read | Passed |
| Authoritative CRDT replacement convergence | Passed |
| 2.5 MiB shared-volume upload, exact 206 range and full read on peer | Passed |
| PostgreSQL dump + content archive restore, media bytes, post-recovery edit | Passed |
| Second backup and restart | Passed |
| Redis outage readiness 503 and recovery | Passed |
| Node B stop, write on A, B restart recovery | Passed |
| Injected malformed CRDT event reset recovery | Passed |
| PostgreSQL outage API/readiness 503 and pooled recovery | Passed |
| Rolling node B then node A replacement | Passed (same schema version) |
| Cross-version v6→v7 rolling migration (`scripts/smoke-rolling-migration.ps1`) | Passed (spec 474; mixed v6/v7 nodes, legacy and v7 content, old-image guard) |

The verification date, image digest, versions, workspace/page/media ids and
content SHA-256 are recorded in `target/multi-node/summary.json` (a build
artifact; the command and results are documented here). The rehearsal cleans
up its containers, network and volumes.

## 8. Cross-version rolling migration (v6→v7→v8, specs 474 and 481)

PostgreSQL schema v7 adds nullable `cluster_content_objects.size_bytes`
metadata with a `cluster_content_size_bytes` trigger that maintains the value
on every insert or byte update. The migration is metadata-only (no table
rewrite or backfill): pre-migration rows keep `NULL` and v7 length queries fall
back to `octet_length(bytes)::bigint`, while v6 nodes that insert or update
only the original columns keep the trigger-maintained value automatically.
v6 length queries continue to use `octet_length(bytes)` on rows written by v7.

`pwsh -File scripts/smoke-rolling-migration.ps1` runs the independent
cross-version N→N+1 rehearsal:

1. Builds the previous v6 image from git revision `b3c920e` in a detached
   temporary worktree and the next v7 image from the current tree.
2. Starts two v6 nodes on PostgreSQL 16 and Redis 7 using the PostgreSQL
   content store (so schema v7 content rows are exercised); creates a page,
   uploads 512 KiB media read by both nodes, and verifies v6 CRDT convergence.
3. Replaces node B with the v7 image. The new node applies schema v7; the
   still-running v6 node A continues serving. It verifies the migrated schema
   version, column/trigger presence and untouched legacy row, then checks mixed
   v6→v7 and v7→v6 page writes, media uploads/range reads in both directions,
   trigger-populated metadata and mixed-version CRDT convergence.
4. Replaces node A with the v7 image, verifies all three media objects by full
   bytes, SHA-256 and bounded range reads from both nodes, and performs a final
   post-upgrade write.
5. Starts the old v6 image against the migrated database and confirms it fails
   closed with `database schema version 8 is newer than supported version 6`.
   Restarting an old image after v7/v8 is applied is therefore not supported;
   replace old nodes with the new image instead of restarting them on the
   migrated database. The current script asserts schema version 8 (v7 adds the
   content-size trigger and v8 adds durable publication identities, spec 481)
   while still exercising the v6→v7 content migration.

The rehearsal writes `target/rolling-migration/summary.json` and node/guard
logs, removes its containers, network, temporary worktree and built images on
exit, and is opt-in because it builds a previous git revision and the current
server image with Docker. Recorded result (2026-12-21, spec 474): **passed**.
