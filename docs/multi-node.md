# Multi-node operations guide (spec-408, ADR-023)

**Deployment decision.** Use a single server for live editing until external
PostgreSQL/Redis and multi-container rehearsal are completed. The in-process
two-node harness now uses the authoritative persisted collaborative generation
model in [ADR-025](adr-025-authoritative-collaborative-generations.md) and
verifies missing-origin REST/CRDT replay without duplication or persistence of
duplicated text (spec 461). Manual webhook retry persistence reporting now
returns explicit failure/unconfirmed outcomes and reconciles uncertain
acknowledgments (spec 462). The configuration below describes prerequisites for
integration work.

This guide records the supported deployment modes, the multi-node
coordination contract, recovery procedure and honest readiness limits. Read it
with `docs/adr-023-multi-node-consistency.md` and `docs/deployment.md`.

## 1. Supported modes

| Mode | `ION_OF_NOTES_DEPLOYMENT_MODE` | Database | Media | Realtime / workers | Node ID |
| --- | --- | --- | --- | --- | --- |
| Local desktop | `local-desktop` | JSON files, SQLite (or local profile) | Local files | In-process | optional |
| Single-node self-hosted | `single-node-self-hosted` | SQLite or PostgreSQL | Local files | In-process | optional |
| Multi-node self-hosted | `multi-node-self-hosted` | PostgreSQL (required) | Shared object/content store (required) | Shared distribution and worker ownership (required) | non-empty unique `ION_OF_NOTES_NODE_ID` |

The API server validates these combinations at startup. Unknown modes/values
and incomplete multi-node configurations fail with actionable errors; a
multi-node mode without explicit shared `ClusterWiring` fails closed instead of
silently using process-local coordination. In `local-desktop` mode, an explicit
SQLite declaration requires `--database`, an explicit JSON declaration rejects
`--database`, and the default environment-only local mode keeps the historical
JSON-without-flag / SQLite-with-`--database` selection.

Relevant environment variables:

```sh
ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted
ION_OF_NOTES_NODE_ID=node-a
ION_OF_NOTES_DATABASE_BACKEND=postgres
ION_OF_NOTES_MEDIA_BACKEND=shared
ION_OF_NOTES_REALTIME_BACKEND=shared
ION_OF_NOTES_WORKER_BACKEND=shared
ION_OF_NOTES_POSTGRES_URL=postgres://user:pass@host/db
```

## 2. Coordination contract

Attach a `ClusterWiring` to each `WorkspaceServer` with:

- `RevisionCoordinator`: a timed exclusive lease per workspace and a mirror
  of the durable workspace revision (`acquire`, `revision`, `commit`). REST
  and CRDT mutations reload shared state under the lease before dispatch.
  An atomic snapshot store accepts workspace and collaboration changes before
  the node advances the mirror. The next lease holder repairs a lagging mirror
  from durable state (ADR-024).
- Cluster mutation outcomes survive a node restart. Clustered v2 writers may
  supply a UUID key and retry the same request after an uncertain response.
  WebSocket CRDT retries use the same member, page and update bytes to find
  the previous outcome (spec-429).
- `ContentStore`: workspace-scoped upload bodies (`put`, `get`, `len`,
  `delete`, `list`). Local files and the deterministic in-memory shared adapter
  are implemented; ObjectStore needs a production adapter.
- `ClusterEventBus`: ordered `ClusterEvent`s (`Change`, `ChangeWithReseed`,
  `CrdtUpdate`, `Awareness`, `PresenceLeft`, `AccessChanged`, `AuthChanged`)
  with bounded
  resume and explicit reset when a cursor is too old. Document publications
  are committed in the shared document store and remain pending through a
  process restart. Cluster nodes drain them in insertion order. The event bus
  reuses the sequence for a publication ID it still retains. Ephemeral retry
  work remains in process memory. A consumer acknowledges an envelope after
  applying its effects. On failure it retries that envelope before processing
  later events. After a history gap, the reset remains pending until shared
  workspace and collaboration reload succeeds and the node sends `Resync`.
  Later events replay from the sequence saved when the gap was detected.
  Each pull applies up to 256 events and compares the applied sequence with
  the target observed in that page. The periodic consumer continues replay on
  its next tick. Requests that require a current projection return temporary
  unavailability when a pull reports outstanding work through that target.
  REST changes carry their exact generation replacement updates so a
  catching-up node applies CRDT transitions in event order before later
  `CrdtUpdate` events. Each initialized page has one authoritative complete Yrs
  document state in `cluster_crdt_documents`, committed with the workspace,
  collaboration, publication and outcome (ADR-025, spec 461). Local node
  documents are caches: missing documents load from shared storage or seed
  lazily under the workspace lease, replacement planning hydrates the
  authoritative previous document, remote events reload shared state, and reset
  recovery reloads the stored generation instead of independently rebuilding
  divergent histories. The local realtime hub is fed from the bus by the
  bridge.
- `WorkerCoordinator`: expiring generation-fenced job leases (`claim`, `renew`,
  `release`, `owner`). The webhook worker claims `webhooks:<workspace>` before
  flushing/sending and renews before applying results; stale results are
  discarded. Weekly digest delivery claims a deterministic per-member/period
  lease and renews it before completion, and browser-push cleanup claims a
  per-subscription lease; digest, browser-push and webhook outbox mutations
  all run under the workspace lease with authoritative reload and event
  catch-up.

In this repository the contract is implemented and verified with shared
in-memory adapters in `src/cluster/` and `tests/cluster.rs`. External
PostgreSQL/Redis adapter wiring and a real multi-container deployment are the
remaining operational integration gate; do not enable
`multi-node-self-hosted` via the CLI until that wiring is supplied.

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

## 4. Backup and restore with shared media

1. Quiesce writers across all nodes (stop the service or block ingress) before
   taking a backup.
2. Back up the authoritative database **and** the shared content store at the
   same snapshot boundary. SQLite `--backup-workspace` bundles database and
   upload bodies; PostgreSQL deployments must snapshot the database and shared
   object storage consistently.
3. Restore into fresh storage, run the application-aware verifier, and check
   that every completed upload referenced by the database exists with matching
   bytes in the restored content store.
4. Start one node, verify login, pages, versions, comments, images/videos and
   permissions, then start additional nodes with distinct `ION_OF_NOTES_NODE_ID`
   values and verify cross-node reads/writes and reconnection.
5. Take a second backup after a post-recovery edit and restart once more.

The offline SQLite bundle rehearsal (`scripts/smoke_backup_restore.py`,
spec-383) is operationally verified for single-node data. A PostgreSQL +
shared-content multi-node backup/restore rehearsal remains an operational
verification gate.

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
| Content store unavailable | Upload/read fails explicitly; metadata writes roll back upload cleanup; health/readiness should reflect outage |
| PostgreSQL/Redis unavailable | Requests fail with explicit service errors; do not fall back to unshared local coordination |

## 6. Readiness status

| Level | Status | Evidence |
| --- | --- | --- |
| Designed | Complete | ADR-023, specs 401-408 |
| Implemented | Complete | `src/cluster/*`, server wiring/bridge/worker fencing |
| Integration verified | Complete (deterministic harness) | `tests/cluster.rs` two-node HTTP/WebSocket/concurrency/interruption tests |
| Runtime verified | Pending | Real PostgreSQL + Redis + multiple containers have not been exercised |
| Operationally verified | Pending | Multi-node backup/restore, failure injection and rolling upgrade rehearsal remain required |
