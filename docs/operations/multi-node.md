# Multi-node operations

**Deployment decision.** Use a single server for most self-hosted installs.
Multi-node self-hosted mode is implemented and verified by the container
rehearsal in section 7 (specs 472-473): PostgreSQL 16, Redis 7 and a shared
content path or PostgreSQL content table coordinate independent nodes. Keep
the database, Redis and shared content snapshot aligned in backups.

This guide records the supported deployment modes, the multi-node
coordination contract, recovery procedure and readiness limits. Read it with
`docs/adr/adr-023-multi-node-consistency.md` and `docs/operations/deployment.md`.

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
# Optional durable publication identity retry horizon (ms, default 7 days).
ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS=604800000
```

Each node must have its own writable `ION_OF_NOTES_DATA_DIR` for local staging
and remembered-session files. `ION_OF_NOTES_SHARED_CONTENT_DIR` points at a
directory mounted from shared storage visible to every node.

## 1.1 Client failover behavior and Android node topology

The native client accepts multiple endpoints in Settings → Server / the
onboarding Server URL field (comma, semicolon or newline separated). Order is
priority order; duplicates are removed and every endpoint must satisfy the
HTTPS/WSS rule (plaintext only on loopback). The field keeps the configured
list, remembers the last reachable node, and shows the **Active node** plus
**Failover ready** and a failover-connected status when the active node is not
the first configured primary.

Connection and restore behavior:

1. Login and remembered-session restore try the last known-good endpoint first,
   then the configured order, and stop at the first healthy node. Login errors
   list the attempted endpoints. Older single-URL `remote-session.json` files
   remain readable; new optional fields `failover_urls` and `last_good_url`
   store the list and the selected node without moving the credential-store key
   (`base_url|email`).
2. A live session fails over automatically on a transport error (connection
   refused, timeout, DNS failure) or a 502/503/504 response: REST, CRDT, media
   download and WebSocket reconnect share one endpoint pool, so a node that
   returns after a restart becomes reachable again without re-login. HTTP 4xx
   responses (authentication/validation errors) do not fail over.
3. The WebSocket reconnect loop uses the same pool and resumes from the last
   cursor (`?since=`). Cluster event history replays changes that happened on
   the other node; a full resync still occurs when the server reports a history
   gap.
4. Account mutations and the browser-settings link target the active endpoint.
   When node A goes offline, node B keeps serving the shared workspace and the
   client switches to it; when A returns, the client stays on the last-good
   node until the user reorders endpoints or reconnects, avoiding flapping.
5. Nodes are stateless application processes over shared PostgreSQL, Redis and
   content storage. Shared content must be in the PostgreSQL
   `cluster_content_objects` table (omit `ION_OF_NOTES_SHARED_CONTENT_DIR`) or
   on a filesystem mounted by every node.

### Linux + Android server nodes (development topology)

An Android tablet can run the headless server binary built with
`postgres,redis` (`scripts/bash/package-android.sh` /
`scripts/powershell/package-android.ps1`). Because Android cannot mount the
Linux container filesystem, use PostgreSQL content storage and bridge the
database/Redis ports to the host with ADB for local rehearsals:

```sh
# Host: start PostgreSQL/Redis on loopback (Docker or local services), e.g.
#   127.0.0.1:15432 and 127.0.0.1:16379 with database ion_multi
adb push dist/android-arm64-v8a/ion-of-notes-server /data/local/tmp/
adb shell chmod 755 /data/local/tmp/ion-of-notes-server
adb reverse tcp:15432 tcp:15432
adb reverse tcp:16379 tcp:16379
adb shell 'ION_OF_NOTES_OWNER_PASSWORD=secret \
  ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted \
  ION_OF_NOTES_NODE_ID=node-android \
  ION_OF_NOTES_DATABASE_BACKEND=postgres \
  ION_OF_NOTES_MEDIA_BACKEND=shared \
  ION_OF_NOTES_REALTIME_BACKEND=shared \
  ION_OF_NOTES_WORKER_BACKEND=shared \
  ION_OF_NOTES_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:15432/ion_multi \
  ION_OF_NOTES_REDIS_URL=redis://127.0.0.1:16379 \
  ION_OF_NOTES_DATA_DIR=/data/local/tmp/ion-android-data \
  /data/local/tmp/ion-of-notes-server --serve 127.0.0.1:8787'
adb forward tcp:8787 tcp:8787
```

The Linux node uses the same PostgreSQL/Redis URLs at the host ports and a
unique `ION_OF_NOTES_NODE_ID=node-linux`. Configure the client with both
reachable endpoints (for example `https://node-linux.example,
https://node-android.example` in production, or forwarded loopback URLs in a
development rehearsal). Stopping either node leaves the other serving
workspace reads/writes and CRDT; the client failover pool switches to the
remaining node and the platform rehearsal in
`scripts/bash/smoke-android-node.sh` (PowerShell counterpart
`scripts/powershell/smoke-android-node.ps1`, shared Python engine
`scripts/smoke_android_node.py`) records the evidence.

Run the rehearsal on a connected unlocked tablet:

```bash
bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --profile debug
pwsh -File scripts/powershell/smoke-android-node.ps1 -Serial RXGL80HHHSP -Profile debug
# reuse already-built binaries:
bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --skip-build
```

R31 re-verified on 2027-01-01 with the same physical tablet (`SM-X230`,
`RXGL80HHHSP`): both nodes started over disposable PostgreSQL 16 and Redis 7,
Redis contained shared `ion:rate:*` keys while both served the same session,
and stopping the Linux desktop node left the Android node ready and accepting
writes; restarting Linux returned the Android-acknowledged write. Summary and
logs are in `target/android-node/summary.json`, `target/android-node/linux-node.log`
and `target/android-node/android-node.log`. This directly covers the desktop
shutdown use case where the tablet server keeps access available.

Earlier recording: 2026-12-29 on Galaxy Tab A11+ Wi-Fi `SM-X230` (Android 17 / API 37)
with `node-linux` + `node-android`, disposable PostgreSQL 16 and Redis 7
containers, PostgreSQL `cluster_content_objects` media storage (no shared
filesystem) and `adb reverse` for the database/Redis ports plus `adb forward`
for the Android HTTP endpoint: both nodes became ready; a Linux session worked
on Android and revocation propagated; page create/edit, Android-seeded CRDT +
Linux REST replacement and a 512 KiB media upload (full + 206 range byte
exact) passed across nodes; with Android offline Linux stayed ready and
accepted a write that Android read after restart; with Linux offline Android
stayed ready and accepted a write that Linux returned after restart. Summary
and logs are in `target/android-node/summary.json`,
`target/android-node/linux-node.log` and `target/android-node/android-node.log`.
The rehearsal asserts both nodes use distinct `ION_OF_NOTES_NODE_ID` values
and shared PostgreSQL/Redis; two standalone SQLite nodes are not a redundant
cluster. Plain ADB tunnels are development-only; production Android nodes must
be reached over HTTPS/WSS.

## 2. Coordination contract

`app::serve` attaches `ClusterWiring` to each `WorkspaceServer` in
`multi-node-self-hosted` mode. Production shared adapters live in
`src/cluster/postgres/` on the same PostgreSQL pool as the authoritative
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
  (spec 476). Expected-revision validation locks the authoritative workspace
  and collaboration rows in fixed order before comparing revisions so
  concurrent writes sharing one valid lease cannot both commit (spec 487).
  Startup seeding is serialized under an advisory lock in a short transaction,
  then existing documents are read through a fresh repeatable-read snapshot so
  startup racing active writers returns one committed pair (spec 486). Ordinary
  page and block edits carry an explicit `ClusterWriteScope` so only affected
  rows are read/serialized; structural replace/import/move paths keep the full
  snapshot path (spec 493). Acquisition bounds pool checkout, connection
  creation, advisory locks, row locks, statements, commit and cleanup with the
  caller deadline and evaluates expiry with post-lock database time (specs
  488, 490). Worker claim/renew also read database time after locking the
  ownership row (spec 489).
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
  divergent histories. Existing generation documents apply authoritative
  replacements in place under their existing client id and monotonic clock
  without copying complete history; lazily seeded documents observed by a
  client still move once to a fresh generation id (spec 559). Compact CRDT
  checkpoints carry a metadata generation/baseline; exceeding the retained
  history budget produces a deterministic fresh document, replicates a reset
  reseed to peers and publishes `CrdtReset` so stale clients rebase offline
  block text edits and apply the full snapshot with the new generation (specs
  563, 566). The local realtime
  hub is fed from the bus by the
  bridge. PostgreSQL stores sequences in `cluster_event_sequences`, retained
  envelopes in `cluster_events`, and durable publication identities in
  `cluster_event_publications`. Schema v9 backfills identities for retained
  legacy events; the publisher also discovers retained legacy rows written by
  an older node after migration (spec 485). Unacknowledged legacy pending rows
  with an already-evicted event republish once under the same publication ID.
  Identities are pruned lazily beyond the configured retry horizon (default
  7 days) while any identity referenced by `cluster_publications` is retained
  (spec 494, ADR-026).
- `WorkerCoordinator`: expiring generation-fenced job leases (`claim`, `renew`,
  `release`, `owner`) stored in `cluster_worker_leases`. Each lease carries a
  `renewal_revision` operation identity within its generation: claim/takeover
  starts at 0, every successful renewal increments it, and release/compensation
  matches `job_id`, `owner`, `generation` and `renewal_revision` exactly so a
  delayed compensation from an older failed renewal cannot clear a newer
  successful renewal (schema v15, specs 539-541). The webhook worker claims
  `webhooks:<workspace>` before flushing/sending and renews before applying
  results; stale results are discarded. Weekly digest delivery claims a
  deterministic per-member/period lease and retains the renewed lease before
  completion, and browser-push cleanup claims a per-subscription lease; digest,
  browser-push and webhook outbox mutations all run under the workspace lease
  with authoritative reload and event catch-up.
- Ownership cleanup/compensation: `src/cluster/postgres/ownership.rs` applies
  a shared bounded cleanup contract independently of the primary operation
  deadline (50 ms pool checkout, 10 ms lock, 25 ms statement budgets) and
  classifies each result as `CleanupOutcome::{Cleared, AlreadySuperseded,
  AlreadyExpired, Deferred, Uncertain}`. Failures are counted and logged via
  `OwnershipCleanupMetrics` without replacing the primary operation error
  (spec 542). When workspace acquisition cleanup cannot clear its exact token
  within that budget, the workspace/node/token tuple is retained in a bounded
  deduplicated deferred queue (max 64), retried by
  `PostgresSharedAdapters::retry_deferred_ownership_cleanups()` and bounded
  maintenance, and reported through `deferred_pending`/`deferred_recovered`
  (spec 543); workspace lease TTL remains the final safeguard. Worker cleanup
  and workspace acquisition are covered by deterministic delay plus row-lock
  contention matrices (spec 544).
- Readiness: `/ready` probes the content backend, the cluster revision store
  and the shared Redis rate limiter through `validate_readiness`. PostgreSQL
  connections use bounded connect and TCP user timeouts; Redis connections use
  bounded read/write timeouts; the connection pool discards closed clients
  instead of reusing them after a database or Redis restart. Lease and worker
  expiry use the database clock and acquisition deadlines bound pool checkout
  and lock attempts. Worker generations persist across release, subscriptions
  surface history gaps as `ResetRequired`, durable publication identities
  survive event retention eviction, and startup/maintenance sweeps prune
  expired identities while preserving pending rows.

Schema migrations through v16 in `src/store/postgres/migrations.rs` create
shared lease, event and content tables, content-size metadata (v7), durable
publication identities (v8), legacy identity backfill (v9), identity timestamp
metadata (v10), collaboration snapshot hashes (v11), execution-time timestamp
default and zero repair (v12), an event-insert identity trigger for
previous-version writers (v13), the retention index (v14), worker renewal
operation identity `renewal_revision BIGINT NOT NULL DEFAULT 0` (v15, old
writers omit the column and receive the default) and the durable deferred
ownership cleanup table `cluster_deferred_ownership_cleanups` (v16, capped at
64 token-specific entries). Lease/worker expiry uses
execution-time PostgreSQL clock inside ownership writes plus post-commit
authoritative validation; acquisition deadlines cover pool checkout,
connection creation, advisory tries, row locks, statements, commit and
bounded cleanup; worker generations persist across release; publication
identities are retained for the configured retry horizon while pending rows
stay protected and are pruned in bounded batches. Deferred workspace cleanup is persisted in schema v16 and retried after
restart; publication maintenance discovers eligible workspaces through
deterministic keyset pages with resumable progress and independent row,
workspace (default 1,000), batch (default 100) and elapsed-time (default 30 s)
budgets, and the web router runs bounded maintenance slices periodically
without holding the shared server mutex (interval default 60 s, configurable
with `ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS`). Startup maintenance uses
a bounded 1-second budget and logs when it stops before completion (specs
545-547, 556-557). Ordinary and structural server edits carry `ClusterWriteScope`
page/block/diff scopes so only affected rows are written. Coherent projections
are reused when lightweight workspace/collaboration revision+marker checks
match the locally loaded state; when revisions change, per-page content markers
let PostgreSQL load only changed/removed pages and changed collaboration,
falling back to one coherent snapshot for adapters that opt out of markers or
return inconsistent deltas (specs 559, 561). Full-scope writes pass their
persisted baseline so unchanged copy-on-write or reparsed equal block JSON is
reused server-side during COPY staging while changed/new blocks serialize once; scoped page/block writes
reuse unchanged block rows without serialization (specs 559, 562, 564). The
schema version guard rejects databases newer than the supported version (v16).

## 3. Session, authorization and realtime consistency

Sessions live in the shared `AuthStore`. Logout, password reset, account
deletion and member-session revocation publish `AuthChanged`; each node clears
its local session/ticket caches and re-resolves in the shared store. Each
clustered request checks lightweight authoritative document revisions/markers:
unchanged nodes reuse their coherent projection, while document changes load
only affected pages through the page-delta projection and share/role changes
reload collaboration state (removed page access returns 403; PostgreSQL and
SQLite both implement markers, while custom marker-opt-out adapters fall back
to a complete coherent snapshot).
WebSocket login pulls pending events and ensures a current projection before
accepting a connection; event cursor discontinuities in either direction force
reset.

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
are operationally verified for two nodes by `scripts/powershell/smoke-multi-node.ps1`
(spec 473).

## 5. Failure handling

| Failure | Expected behavior |
| --- | --- |
| Node process exits | Other nodes continue; workspace lease released/expired; restarted node reloads shared state |
| Request arrives at stale node | Lease + shared-store reload prevents stale projection writes; snapshot reads sync clustered state |
| Event cursor older than retained log | `reset_required` forces shared-state reload/cache clear instead of silently missing events |
| Malformed cluster event | The node flags the sequence, reloads authoritative state, and sends `Resync` before applying later events |
| Worker stops mid-cycle | Lease expires; another node claims with higher generation; stale worker/renewal operation identity cannot renew/apply/release |
| Superseded cleanup/release is delayed | Full identity match (`job_id`, `owner`, `generation`, `renewal_revision`) makes stale compensation inert; newer successful renewal survives |
| Ownership cleanup blocks or fails | Bounded compensation budget (50 ms pool / 10 ms lock / 25 ms statement); outcome is classified and counted, primary error preserved; workspace cleanup is persisted token-specifically in schema v16 (max 64, deduplicated) and retried by periodic background maintenance, with TTL fallback |
| Maintenance sweep hits its budget | Startup sweep stops within 1 s and logs; periodic background and direct maintenance slices remain resumable by workspace cursor with independent row/workspace/batch/time limits |
| Session revoked on node A | Auth invalidation event clears node B cache; shared-store lookup rejects token with 401 |
| Share/role changed on node A | Authorization uses reloaded shared collaboration state on node B |
| Content store unavailable | Upload/read fails explicitly; metadata writes roll back upload cleanup; `/ready` reflects the backend outage |
| Redis unavailable | `/ready` returns 503 until Redis recovers; requests use the existing conservative local contingency for rate counting without sharing workspace state |
| PostgreSQL unavailable | Requests fail with explicit 503 responses; do not fall back to local coordination; `/ready` returns 503 and recovers after restart |

## 6. Readiness status

| Level | Status | Evidence |
| --- | --- | --- |
| Designed | Complete | ADR-023, specs 401-408 |
| Implemented | Complete | `src/cluster/*`, `src/cluster/postgres/`, server wiring/bridge/worker fencing, startup composition |
| Integration verified | Complete for schema v16 behavior | `tests/cluster.rs` deterministic two-node harness including clustered CRDT checkpoint reset propagation; `tests/multi_node_postgres/` real PostgreSQL adapters, delayed ownership, renewal/cleanup identity, durable deferred recovery, periodic maintenance, page-delta projection, baseline shared-block/reparsed/scoped JSON reuse, trigger/retention, maintenance budgets/fairness, contention, cursor, recovery/generation matrix and two-node server flow (53 tests); schema v12-16 migration shapes; opt-in `worker_lock` and larger clustered/amplification benchmark reruns |
| Runtime verified | Complete | `scripts/powershell/smoke-multi-node.ps1` (2026-12-21, recorded image): independent containers, PostgreSQL 16.16, Redis 7.4.12, shared content volume, cross-node auth/pages/CRDT/media |
| Operationally verified | Complete | `scripts/powershell/smoke-multi-node.ps1` (2026-12-21): backup/restore, Redis/PostgreSQL/node outage recovery, malformed-event reset, rolling node replacement; rolling migration rehearsal `scripts/powershell/smoke-rolling-migration.ps1` (2026-12-27, commit `850af42`, specs 474/496/501/538/556/557): recorded schema 6→16 on PostgreSQL 16.16 and Redis 7.4.12 (`target/rolling-migration/summary.json`), mixed-version writes/media/CRDT, retained legacy and post-migration pending publication recovery, blocked-write-during-replacement rollback and old-image guard; R33 maintenance/worker/prolonged-outage rehearsal (spec 0857, 2027-01-02): background maintenance cleared deferred cleanup/pruned expired identities, expired webhook lease reclaimed, both nodes/PostgreSQL/Redis stopped 4 s and recovered acknowledged/post-outage writes (`target/multi-node/summary.json`) |

Residual verification limitations: Android physical-device, IME and
accessibility checks remain pending separately. The last recorded
cross-version Docker rehearsal verified schema 6→16 on 2026-12-27 at commit
`850af42` (PostgreSQL 16.16, Redis 7.4.12, artifact
`target/rolling-migration/summary.json`), including v12 timestamp default/repair,
v13 legacy identity trigger, v14 retention index, v15 worker renewal identity
and v16 durable deferred cleanup; schema 6→11 and the earlier 6→14 rehearsal at
`df73755` remain historical evidence in specs 474/496/501/538. The older v6
image refuses to restart after a newer schema is applied, so the documented
migration order (section 8) replaces old nodes without restarting the previous
image against the migrated database.
Current open residual scope is listed in
[current open findings](../review-response.md#current-open-findings).

## 7. Independent multi-node operational verification plan (spec 470)

The deterministic harness verifies coordination contracts with shared
in-memory adapters. Independent runtime verification uses concrete
multi-process adapters and is executed by `scripts/powershell/smoke-multi-node.ps1`
(spec 473) with separate containers, real PostgreSQL and Redis, distinct
`ION_OF_NOTES_NODE_ID` values and a shared content volume.

### 7.1 Preconditions and implemented adapters

The runtime supplies real shared adapters behind the existing ports:

- PostgreSQL 16+ as the authoritative document and collaboration store,
  including schema migrations through v16 (`cluster_crdt_documents`,
  `cluster_workspace_leases`, `cluster_worker_leases` with renewal operation
  identity, `cluster_event_sequences`, `cluster_events`,
  `cluster_content_objects`) and the durable `cluster_publications` /
  `cluster_mutations` transaction path.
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

`pwsh -File scripts/powershell/smoke-multi-node.ps1` passed with Docker Desktop, external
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
| Cross-version rolling migration (`scripts/powershell/smoke-rolling-migration.ps1`) | Passed (2026-12-27, commit `850af42`, specs 474, 496, 501, 538, 556, 557; schema 6→16, PostgreSQL 16.16, Redis 7.4.12, mixed old/current nodes, legacy and current-schema content, retained and post-migration pending publication recovery, blocked-write-during-replacement, old-image guard; `target/rolling-migration/summary.json`) |

The verification date, image digest, versions, workspace/page/media ids and
content SHA-256 are recorded in `target/multi-node/summary.json` (a build
artifact; the command and results are documented here). The rehearsal cleans
up its containers, network and volumes.

## 8. Cross-version rolling migration (current v6→v16; last recorded Docker rehearsal v6→v16, specs 474, 481, 494, 496, 500, 501, 507-508, 512, 520, 538, 539, 556 and 557)

PostgreSQL schema v7 adds nullable `cluster_content_objects.size_bytes`
metadata with a `cluster_content_size_bytes` trigger that maintains the value
on every insert or byte update. That migration is metadata-only (no table
rewrite or backfill): pre-migration rows keep `NULL` and current length queries
fall back to `octet_length(bytes)::bigint`, while old-schema nodes that insert
or update only original columns keep the trigger-maintained value
automatically. Schema v8 adds `cluster_event_publications`; v9 backfills
identities for retained legacy events; v10 adds `recorded_at_ms` for the
bounded identity retention policy (ADR-026); v11 adds `snapshot_sha256` to
`collab_versions` for incremental history validation (spec 500); v12 defaults
and repairs `recorded_at_ms` for previous-version writers (spec 507); v13 adds
the `cluster_events` insert trigger that registers publication identities
before an older event can be evicted (spec 508); v14 adds the composite
retention index used by batched cleanup (spec 512); v15 adds worker renewal
operation identity `renewal_revision BIGINT NOT NULL DEFAULT 0` so old writers
omit the column and receive the default while new writers advance it on each
renewal (specs 539-541); v16 adds the additively-created durable deferred
ownership cleanup table (spec 556). Legacy pending publications whose event
row survives migration are acknowledged without a new sequence, events written
by an older node after migration are registered by the trigger/retry path, and
identities older than the horizon are pruned only when not pending. The
recorded Docker rehearsal below covers through v16.

`pwsh -File scripts/powershell/smoke-rolling-migration.ps1` derives the previous/current
schema versions from the source migration runner and runs the independent
rolling rehearsal:

1. Builds the previous v6 image from git revision `b3c920e` in a detached
   temporary worktree and the current image from the current tree.
2. Starts two v6 nodes on PostgreSQL 16 and Redis 7 using the PostgreSQL
   content store; creates a page, uploads 512 KiB media read by both nodes, and
   verifies v6 CRDT convergence.
3. Seeds a retained legacy event and matching pending publication row while
   old nodes run (simulating an interrupted acknowledgement before upgrade).
4. Replaces node B with the current image. It verifies the migrated schema
   version, size metadata column/trigger and untouched legacy row, backfilled
   publication identity, then issues an authenticated request that
   acknowledges the legacy pending row without duplicating the event or
   advancing the sequence. It also inserts a retained publication row as an
   old node would after migration and verifies the new node discovers it at
   the original sequence through HTTP. Mixed old/current page writes, media
   uploads/range reads and CRDT convergence are then exercised.
5. Replaces node A with the current image while an old-schema PATCH write to
   node A is actively blocked by a `workspace_meta` row lock; the old node is
   stopped, its stale lease simulated as expired, and the replacement verifies
   the uncommitted blocked title rolled back while the confirmed title is
   preserved (spec 501). It then verifies all media objects by full bytes,
   SHA-256 and bounded range reads from both nodes, and performs a final
   post-upgrade write.
6. Starts the old v6 image against the migrated database and confirms it fails
   closed with a `database schema version 16 is newer than supported version 6`
   error (recorded 2026-12-27 on commit `850af42`; the script derives the
   current schema from source; earlier schema 6→14 at `df73755` remains
   historical evidence). Restarting an old image after a newer schema is
   applied is therefore not supported; replace old nodes with the new image
   instead of restarting them on the migrated database.

The rehearsal writes `target/rolling-migration/summary.json` with derived
schema labels, publication sequences and node/guard logs, removes its
containers, network, temporary worktree and built images on exit, and is
opt-in because it builds a previous git revision and the current server image
with Docker. Recorded result (2026-12-27, commit `850af42`, PostgreSQL 16.16,
Redis 7.4.12, clean working tree): **passed** (schema 6→16; artifact
`target/rolling-migration/summary.json`, scenarios
`legacy-pending-publication-recovery` at sequence 4,
`late-legacy-publication-recovery` at sequence 5,
`mixed-version-old-write`, `mixed-version-new-write`,
`mixed-version-content`, `mixed-version-crdt`,
`blocked-write-during-replacement`, stage A/B schema v16 upgrade and
`old-image-rejects-schema-16`; artifact ignored by git). The earlier
2026-12-22 schema 6→11 result on commit 959b471 and the 2026-12-27 schema 6→14
result on commit `df73755` (`target/review16-77547382/summary.json`) remain
historical evidence in specs 496/501/538; schema 12-16 are integration
verified and included in the recorded Docker rehearsal.

## 8. Backup and restore for PostgreSQL multi-node deployments

The SQLite workspace bundle does not cover multi-node deployments. Use the
PostgreSQL bundle scripts for a small or medium self-hosted installation:

```sh
ION_OF_NOTES_POSTGRES_URL=postgres://user:pass@db/ion \
ION_OF_NOTES_POSTGRES_BACKUP_DIR=/backups/postgres \
ION_OF_NOTES_SHARED_CONTENT_DIR=/shared-content \
bash scripts/bash/backup-postgres.sh
```

- `backup-postgres.sh` runs `pg_dump --format custom`, verifies the dump with
  `pg_restore --list`, archives `ION_OF_NOTES_SHARED_CONTENT_DIR` as
  `content.tar.gz` when that mode is used, writes a versioned `manifest.json`
  with SHA-256 hashes and publishes a `COMMITTED` bundle atomically. The URL
  password is moved to `PGPASSWORD` and never printed. If media lives in the
  PostgreSQL `cluster_content_objects` table, leave the shared content variable
  unset: the dump already contains media and database in one consistent
  snapshot.
- With shared filesystem media, the database dump and file archive must describe
  the same moment. `pg_dump` is transactionally consistent by itself; quiesce
  writers or take a filesystem snapshot of the shared directory in the same
  maintenance window before running the archive (the CI rehearsal stops both
  nodes for this reason). The script acquires a job `flock` and verifies
  hashes, but cannot make an externally mounted filesystem transactional.
- `restore-postgres.sh <bundle>` validates `COMMITTED`, manifest version and
  hashes before invoking `pg_restore --exit-on-error --single-transaction
  --no-owner --no-privileges`, extracts shared content into a fresh
  `ION_OF_NOTES_SHARED_CONTENT_DIR` (or an empty directory) and refuses
  tampered archives or non-empty destinations. Restore into fresh database and
  content targets, then point all nodes at them.
- Feed the published bundle directory to restic (or copy it offsite) using the
  same retention and immutable/append-only destination guidance as specs
  601-603.

For larger or mission-critical installations, use native PostgreSQL
point-in-time recovery with **pgBackRest** or **WAL-G** (WAL archiving, base
backups, timed restore drills) and coordinate shared content snapshots with the
chosen base-backup timestamp/transaction; alternatively keep media in
`cluster_content_objects` so PITR covers media as well. The logical
`pg_dump` bundle remains the simple self-hosted path and is verified by
`tests/postgres_backup.rs` and the multi-node rehearsal.

### Interrupted filesystem restores (spec 627)

Keep all nodes offline. On Linux the restore locks the destination, writes a
sibling `.restore-pending` manifest fingerprint and publishes verified media
before the PostgreSQL transaction. A failed transaction leaves the marker.
Retry the same bundle against a fresh empty database. The script checks the
existing tree against a fresh extraction with diff before reuse. If the
transaction outcome is unknown, preserve that database and use another empty
one. Never attach nodes while the marker exists. After success check the
expected workspace revision and media references before cutover. No distributed
transaction spans the database and filesystem.


## R32 physical table-node rehearsal (spec 0837/0838)

On 2027-01-01 Linux desktop + `SM-X230` (`RXGL80HHHSP`) nodes were rebuilt from
the R32 source and run over disposable PostgreSQL 16bookworm and Redis 7. The
rehearsal passed cross-node auth/logout, pages, CRDT, media full/range,
Android-offline and Linux-offline recovery directions, Redis shared rate keys
and the functional shared workspace quota (10 requests/6 s: 6 Linux + 4
Android accepted, next request on either node 429 `rate_limited`, next window
reset accepted). All three numbered Linux and three Android run logs are
preserved under `target/android-node-r32-final/` and contain no panic; the
previous synchronous PostgreSQL drop panic was eliminated by spec 0831. The
summary is bound to the package via the R32 evidence bundle (spec 0834/0838).


## R33 maintenance recovery, worker lease and prolonged outage rehearsal (spec 0857)

The multi-node rehearsal starts both containers with
`ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS=1`,
`ION_OF_NOTES_WEBHOOK_INTERVAL_SECS=1` and
`ION_OF_NOTES_CLUSTER_LEASE_TTL_MS=2000` so maintenance and worker recovery are
observable within the test window:

- `maintenance-recovery`: injects a durable
  `cluster_deferred_ownership_cleanups` row plus matching workspace lease and
  an expired publication identity; periodic maintenance clears the lease exact
  token and deferred row and prunes the expired identity.
- `worker-recovery`: injects an expired `webhooks:<workspace>` worker lease at
  generation 42; a live node reclaims it with a higher generation and releases
  it after its cycle.
- `prolonged-outage`: acknowledges a page edit, then stops both nodes,
  PostgreSQL and Redis for 4 seconds (longer than the configured 2-second
  lease TTL), restarts all services, verifies the acknowledged page title and a
  new cross-node write, and verifies maintenance cleanup/publication pruning
  and worker generation recovery resumed after restart.

The run on 2027-01-02 passed on PostgreSQL 16.16 / Redis 7.4.12 with
`MULTI-NODE SMOKE PASSED`; the summary is
`target/multi-node/summary.json`. The deterministic PostgreSQL counterpart is
`tests/multi_node_postgres/ownership.rs::postgres_prolonged_outage_recovers_maintenance_and_worker_ownership_when_configured`.
