# Technical study guide — ion-of-notes

This guide is a didactic map of the technically interesting parts of
`ion-of-notes`, written for a developer who wants to understand the system
deeply in order to learn Rust, desktop development, local-first software and
distributed collaboration. It is a companion to
[architecture](architecture.md), [testing](testing.md),
[requirements](requirements.md), the [specs](../spec/README.md) and the source
tests; it is not a replacement for reading the code.

Every section follows the same study pattern:

1. **Problem** — what user or engineering problem exists.
2. **Mechanism** — how this repository solves it.
3. **Where to read** — files and tests to open.
4. **Limits and trade-offs** — what the solution does not do.
5. **Exercises and questions** — ways to prove understanding without an AI.

Use the local links in each section to jump directly into the implementation.

## 1. The shortest conceptual map

The desktop is **local-first**. A workspace is always available in-process,
and the same client code can also talk to a shared self-hosted server over
HTTP and WebSocket. Persistence is an adapter behind ports; the domain model
does not know about egui, files, sockets or SQL.

```mermaid
flowchart TD
    UI["Desktop UI — egui/eframe"] --> CMDS["Command queue"]
    CMDS --> CLIENT["Client&lt;A&gt;"]
    CLIENT --> API["WorkspaceApi"]
    API --> LOCAL["In-process WorkspaceServer"]
    API --> REMOTE["RemoteApi — REST + WebSocket"]
    REMOTE --> AXUM["Axum/Tokio server"]
    AXUM --> SERVER["WorkspaceServer"]
    LOCAL --> SERVER
    SERVER --> DOMAIN["model + collab"]
    SERVER --> PORTS["WorkspaceStore / CollabStore / SnapshotStore / AuthStore"]
    PORTS --> JSON["JSON files"]
    PORTS --> SQLITE["SQLite"]
    PORTS --> PG["PostgreSQL optional"]
```

The same server implementation (`WorkspaceServer`) answers direct
in-process calls and HTTP/WebSocket requests. This is the core architectural
idea to understand first.

### Where to read

- [`src/client/mod.rs`](../src/client/mod.rs) — `Client<A>`, constructors and
  typed request helpers.
- [`src/server.rs`](../src/server.rs) — `WorkspaceApi`, `RequestTransport`,
  `CollabTransport`, `WorkspaceServer`, persistence/state groups.
- [`src/app.rs`](../src/app.rs) — composition root wiring the concrete
  adapters (`build_server`, `build_desktop*`, `serve`).
- [`tests/architecture.rs`](../tests/architecture.rs) — executable rules that
  keep domain/store free of UI dependencies, keep catalog persistence in the
  session layer and keep transition rules separate from presentation.

## 2. Rust patterns worth studying in this codebase

### 2.1 Ownership, borrowing and copy-on-write

`Page` and `Block` are cheap to clone because their serialized payloads live
inside `Arc`:

- [`crates/ion-model/src/page.rs`](../crates/ion-model/src/page.rs) — `Page(Arc<PageData>)` with
  `Deref`/`DerefMut`; mutation uses `Arc::make_mut`.
- [`crates/ion-model/src/block.rs`](../crates/ion-model/src/block.rs) — `Block(Arc<BlockData>)`
  with shared immutable block payloads.
- [`spec/spec-0268-incremental-block-snapshots.md`](../spec/spec-0268-incremental-block-snapshots.md)
  and [`spec/spec-0246-copy-on-write-persistence-snapshots.md`](../spec/spec-0246-copy-on-write-persistence-snapshots.md)
  explain why: snapshots and history retain many versions; copying unchanged
  blocks would waste memory.

Why it matters: Rust's ownership rules make it natural to ask “who owns this
payload?” and “is this mutation shared?”. `Arc::make_mut` clones only when a
payload is still shared by another snapshot.

### 2.2 Traits, generics and static dispatch

`Client<A>` is generic over `A: WorkspaceApi`. `WorkspaceApi` is a small
composite trait built from `RequestTransport + CollabTransport`. The desktop
uses `Client<DesktopApi>` where `DesktopApi` is an enum choosing local or
remote, while tests inject stubs or real servers.

- Dependency direction: `ui -> client -> server -> model`, `server -> store`.
- The client depends on an abstraction, not a concrete socket.
- Persistence ports are equally small: `WorkspaceStore`, `CollabStore`,
  `SnapshotStore`, `AuthStore`, `RateLimitStore`, `WebhookSender`.
- The composition root (`src/app.rs`) is the only place that knows concrete
  adapters.

### 2.3 Errors, enums and explicit state

The code uses `Result` and context-specific error types rather than global
error strings:

- `WorkspaceError`, `ClientError`, `HandlerError`/`HandlerResult` and
  `UseCaseError` map failures at layer boundaries.
- `DesktopStorageMode` distinguishes `Persistent`, `Temporary { reason }` and
  `Remote`.
- `SessionOwnership` in
  [`src/app/desktop_session.rs`](../src/app/desktop_session.rs) has
  `Available`, `InOperation` and `Recovery`; a workspace operation takes the
  real client/catalog handles instead of substituting placeholders.
- `OperationProgress` (`Running`, `Delayed`) and the transition `Phase` enum
  model departure states explicitly under
  [`src/ui/transition/state.rs`](../src/ui/transition/state.rs).

### 2.4 Threads, channels and `Send`

Rust's standard library is used directly in several places:

- Background persistence worker in
  [`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs) using
  `std::sync::mpsc` and a bounded queue.
- Remote desktop worker in
  [`src/ui/remote_worker.rs`](../src/ui/remote_worker.rs) running blocking
  `ureq` calls off the egui thread.
- Workspace operation worker in
  [`src/app/desktop_session.rs`](../src/app/desktop_session.rs) transferring
  `Client` and `DesktopCatalog` handles to a thread and returning them on
  completion.
- Tokio + Axum in [`src/server/web/`](../src/server/web/mod.rs) for the
  self-hosted HTTP/WebSocket adapter.

### Exercises

- Read `Client<A>` and `WorkspaceServer::new`; explain what is statically
  dispatched, what is dynamically dispatched and why.
- Add a tiny in-memory `WorkspaceStore` test adapter and pass it through the
  composition root without changing the UI.
- Find every place where `Arc::make_mut` is reached from a page or block edit.

## 3. Architecture: ports, adapters and the composition root

### Problem

The desktop must work without a server, but the same application must also
support a shared self-hosted server, multiple persistence backends and many
tests without launching a window or network listener.

### Mechanism

The project follows a pragmatic modular monolith with hexagonal boundaries:

| Boundary | Port | Adapters |
| -------- | ---- | -------- |
| Client transport | `WorkspaceApi`, `RequestTransport`, `CollabTransport` | `DesktopApi` (local enum variant / remote), in-process `WorkspaceServer`, `RemoteApi`, test stubs |
| Persistence | `WorkspaceStore`, `CollabStore`, `SnapshotStore`, `AuthStore` | `JsonStore`, `JsonCollabStore`, `SqliteStore`, optional `PostgresStore` |
| Rate limiting | `RateLimitStore` | in-process limiter, `SqliteStore`, optional `RedisRateLimitStore` |
| Webhooks | `WebhookSender` | `ureq` HTTPS sender, recording test sender |
| Desktop catalog | `CatalogWriter` | JSON file writer, controlled test writer |
| UI actions | `Command` queue + `Client<A>` | `apply_commands`, feature command families |

The UI never mutates server state directly. A frame renders widgets, pushes
`Command` values, then `apply_commands` routes them to feature handlers that
call the `Client`. The transition coordinator handles leaving a workspace or
client only after durability is confirmed.

### Where to read

- [`docs/architecture.md`](architecture.md) — system context, module map,
  request lifecycle, persistence flow and design constraints.
- [`AGENTS.md`](../AGENTS.md) — standing architecture rules, visibility,
  naming and docs conventions.
- [`docs/adr/adr-002-architecture-guidelines.md`](adr/adr-002-architecture-guidelines.md)
  and [`docs/adr/adr-004-modularization-decision.md`](adr/adr-004-modularization-decision.md)
  — why the project stays a layered modular monolith rather than splitting
  crates or layers prematurely.
- [`tests/architecture.rs`](../tests/architecture.rs) — guard tests for
  layer direction, shared widget tokens, catalog ownership, store error
  handling and transition separation.

### Limits and trade-offs

- `IonOfNotesApp` still owns a broad state shell; modules are split by
  responsibility, not by microservice or crate boundaries.
- Reads in HTTP mode use a versioned snapshot, but writes still serialize on
  the workspace mutex.
- Some domain structs expose public fields for JSON/egui editing convenience;
  invariants are enforced at boundaries rather than with private-field
  constructors everywhere.

### Questions to answer

- What would change if the desktop used a totally remote client from the
  start? Which files would change, and which would stay identical?
- Why does `tests/architecture.rs` exist in addition to normal unit tests?
- Why is static dispatch useful for `Client<A>` in tests and in the desktop?

## 4. Local-first persistence and data integrity

### Problem

A desktop workspace must survive crashes, failed writes, interrupted workspace
switches and large editing histories without lying to the user about whether
data is durable.

### Mechanism

**Files and catalog.** The default local profile is SQLite
(`ion-of-notes.sqlite3`, schema v6): normalized workspace pages/blocks,
collaboration state, history, API tokens and desktop catalog metadata/inactive
workspace snapshots. A fresh profile is seeded directly in SQLite; there is no
legacy desktop JSON profile importer, and unrelated JSON files are never
touched. Explicit JSON paths remain supported for compatibility and tests. The
catalog is owned by the desktop session layer
([`src/app/desktop_session.rs`](../src/app/desktop_session.rs)); the UI only
submits a snapshot or proposed selection and observes publication status.
`CatalogWriter` abstracts the write target so tests can pause/fail catalog
writes without real filesystem tricks.

**SQLite shape.** `SqliteStore` in [`src/store/sqlite.rs`](../src/store/sqlite.rs)
normalizes pages and blocks into `workspace_pages`/`workspace_blocks`, stores
workspace metadata and collaboration metadata as JSON, and stores page-history
revisions incrementally in `collab_versions` (spec-286). A snapshot commit
uses one transaction. Legacy collaboration JSON with embedded versions loads
unchanged and migrates into rows on the next persist.

**Ordered background persistence.** The JSON desktop writer runs on a bounded
background worker ([`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs)).
It accepts page/block writes and full snapshots in order, exposes a
durability barrier, returns `DurableRevision` values when acknowledged, and
reloads the durable snapshot after a failed write so in-memory state does not
drift ahead of storage. The desktop `LocalSave` state
([`src/ui/local_save.rs`](../src/ui/local_save.rs)) polls confirmations and
shows saving/saved/error status; the catalog only publishes after durability
is confirmed. Catalog publication itself runs through one ordered
`CatalogPublication` writer in `desktop_session.rs`, coalescing pending
revisions and never publishing an older revision over a newer one.

**History integrity.** Page versions store structured pages lazily in
`PageSnapshot` ([`crates/ion-model/src/page_snapshot.rs`](../crates/ion-model/src/page_snapshot.rs)).
The first full encoding happens on save/API serialization; encoding failures
return `SnapshotEncodingError` explicitly and are never cached as empty JSON.
The SQLite adapter stores each version as a row, pruning with the 50-version
per-page policy in the same transaction.

**Failure and recovery.** If a local profile cannot be opened, the desktop
opens an explicit memory-only temporary workspace, preserves the original
files, offers a recovery-copy export and can retry local storage. Closing with
unexported temporary edits requires an explicit discard.

### Where to read

- [`docs/security/persistence-integrity.md`](security/persistence-integrity.md) — atomic writes,
  failure reload, SQLite schema and backup/restore.
- [`src/store.rs`](../src/store.rs) — ports and JSON adapters.
- [`src/store/sqlite.rs`](../src/store/sqlite.rs) — normalized schema and
  incremental versions.
- [`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs) — worker,
  barriers, recovery and failure accounting.
- [`tests/persistence.rs`](../tests/persistence.rs) — order under
  backpressure, durability acknowledgments, reload after failure, interrupted
  workspace switch.
- [`tests/sqlite_store.rs`](../tests/sqlite_store.rs) — round-trips, page/block
  writes, incremental versions and legacy migration.
- [`tests/app.rs`](../tests/app.rs) — catalog publication, retry, session
  ownership and temporary-workspace behavior.
- [`tests/ui.rs`](../tests/ui.rs) — headless frame tests for failed saves,
  delayed operations and recovery views.

### Limits and trade-offs

- JSON persistence rewrites full documents. The SQLite history table is
  incremental, but the JSON collaboration adapter still writes all history in
  one document.
- The desktop default and standalone SQLite server are single-node; optional
  PostgreSQL/Redis adapters and cluster wiring implement the multi-node
  deployment described in the [multi-node guide](operations/multi-node.md).
- A failed page write stays visible until a full snapshot recovers it; the UI
  must show this state honestly.

### Exercises

- Trace a structural edit from `Command` through snapshot admission to catalog
  publication; identify where the frame can return without waiting for disk.
- Pause the workspace store in `tests/ui.rs`; add a test proving the UI offers
  recovery after the departure deadline.
- Explain why `CatalogPublication` queues at most one in-flight write and one
  latest pending proposal. What invariant would break if all revisions queued
  naively?

## 5. Desktop lifecycle, transitions and recovery

### Problem

A GUI cannot block on slow storage or a remote server, but closing a window,
changing workspaces or replacing a client must not lose pending edits or
expose inconsistent state.

### Mechanism

[`src/ui/transition/`](../src/ui/transition/mod.rs) separates four concerns:

| File | Responsibility |
| ---- | -------------- |
| `state.rs` | intent/phase enums, timing constants, working progress and delay calculation |
| `coordinator.rs` | ownership and departure rules without egui or `IonOfNotesApp` |
| `presentation.rs` | rendering waiting/recovery screens and returning explicit choices |
| `recovery.rs` | applying export, reopen, discard, keep-editing and retry choices |

`src/ui/transition/mod.rs` implements the `IonOfNotesApp` frame orchestration:
`request_close`, `begin_client_transition`, `begin_workspace_operation`,
`handle_shutdown` and `advance_shutdown`. During `Saving` it drains edits,
waits for the persistence barrier and the catalog publication deadline (30 s),
then enters `Ready`. A workspace operation takes exclusive client/catalog
handles on a worker thread and shows `Working`; after the delay threshold it
shows elapsed time plus keep-waiting, recovery export and close-after-completion
actions. If the worker channel disconnects, the session enters `Recovery`,
preserves the visible draft, and lets the user export before reopening or
explicitly closing.

`SessionOwnership` makes unavailable session states explicit instead of
leaving fake placeholder clients behind. The transition architecture is guarded
by a test in [`tests/architecture.rs`](../tests/architecture.rs).

### Where to read

- [`docs/adr/adr-018-desktop-lifecycle.md`](adr/adr-018-desktop-lifecycle.md) — save
  and transition guarantees.
- [`src/ui/transition/`](../src/ui/transition/mod.rs) — state, coordinator,
  presentation and recovery.
- [`src/ui/temporary_workspace.rs`](../src/ui/temporary_workspace.rs) —
  memory-only banner, recovery export and retry.
- [`tests/ui.rs`](../tests/ui.rs) — structural save/close deadlines, failed
  local close, temporary editor, delayed import, held workspace switch,
  stopped worker recovery.
- [`spec/spec-0260-temporary-workspace-recovery.md`](../spec/spec-0260-temporary-workspace-recovery.md)
  through
  [`spec/spec-0281-transition-coordination-extraction.md`](../spec/spec-0281-transition-coordination-extraction.md).

### Questions

- What is the difference between “the write was admitted”, “the write was
  acknowledged” and “the catalog was published”?
- Why is a timeout of an operation not proof that the transaction failed?
- What happens if the user clicks Close while the worker owns the storage?
  Trace the state from `request_close` to viewport `Close`.

## 6. API, server and authorization

### Problem

The same workspace contract must be usable in-process, over HTTP, and from a
browser, while supporting versioning, authorization, limits and automated
clients.

### Mechanism

- **v1 and v2 routes** share use cases in `src/server/usecases/`. v1 stays
  stable; v2 adds `Ion-Of-Notes-Version`, structured `ApiError`, capabilities,
  request IDs, cursor pagination, typed resources and limits.
- **Transport seam:** `WorkspaceApi` composes `RequestTransport` and
  `CollabTransport`. `WorkspaceServer` implements both directly; `RemoteApi`
  maps the same calls to REST and a background WebSocket.
- **Axum adapter:** `src/server/web/` translates HTTP/WebSocket into the same
  server state. Heavy/blocking synchronous work uses `spawn_blocking`; read
  routes project and serialize from a versioned `Arc` snapshot outside the
  workspace lock.
- **Authorization:** `src/server/authorization.rs` resolves the owning page for
  nested resources and checks read/write access; role capabilities come from
  collaboration state. Webhook and some management routes are owner-only.
- **Limits:** request size, rate limits, workspace budgets and block limits
  return explicit status codes and `Retry-After` guidance.
- **Webhooks:** subscription verification, HMAC-SHA256 signatures, aggregation,
  persistent outbox, background retry worker and dead-letter/requeue.
- **Email notifications:** optional authenticated providers (browser push retired by spec 0668)
  (`src/server/email_notifications.rs`, `weekly_digest.rs`,
  `email_notifications.rs`); delivery is access-checked and independent of comment
  creation.

### Where to read

- [`docs/api-contract.md`](api-contract.md) — routes, envelopes, errors,
  WebSocket messages.
- [`src/server/routes/policy.rs`](../src/server/routes/policy.rs) — one
  declarative policy table for capability, limits and route flags.
- [`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs) and
  [`src/server/authorization.rs`](../src/server/authorization.rs).
- [`src/remote/mod.rs`](../src/remote/mod.rs),
  [`src/remote/realtime.rs`](../src/remote/realtime.rs) and
  [`src/remote/windows_acl.rs`](../src/remote/windows_acl.rs).
- [`tests/contract.rs`](../tests/contract.rs), [`tests/web.rs`](../tests/web.rs),
  [`tests/authorization.rs`](../tests/authorization.rs),
  [`tests/webhooks.rs`](../tests/webhooks.rs),
  [`tests/security.rs`](../tests/security.rs).

### Questions

- What is the difference between authenticating a session and authorizing a page?
- Why do read routes release the workspace mutex before projection?
- What happens when a request needs a session token in local `NoAuthStore`
  mode? What changes when a real auth store is configured?

## 7. WebSocket, change feed and CRDT synchronization

### Problem

Collaborative editing needs two distinct things: delivering changes in real
time (WebSocket) and deterministically merging concurrent edits (CRDT). The
project also needs reliable reconnect and resume after disconnects.

### Mechanism

- **Change feed:** every mutation records a `Change` with a sequence number in
  `CollabState`. WebSocket clients connect with a single-use ticket, receive
  `ready` plus backlog after `?since=`, then live `change`/`presence` frames.
  A lagged client gets `resync`. REST writes publish the same change events.
- **Presence/awareness:** cursor and selection awareness are transient
  messages separate from the durable text CRDT. Remote awareness is queued as
  one pending cursor and flushed on reconnect; presence is derived from
  connections and members.
- **CRDT transport:** two paths exist:
  1. HTTP REST routes `/api/v2/crdt/sync` and `/api/v2/crdt/update` used by
     the remote client worker;
  2. WebSocket `crdt_sync`/`crdt_update` frames used by the self-hosted
     server/browser realtime contract.
- **State vector vs sequence cursor:** `?since=` tracks the REST change log
  (ordered change feed). A Yrs **state vector** tracks which CRDT operations a
  document already has, so sync sends only missing operations. They are not
  the same thing.

```mermaid
sequenceDiagram
    participant A as Client A
    participant S as WorkspaceServer
    participant B as Client B
    A->>S: crdt_sync(state_vector)
    S-->>A: missing update + current state_vector
    B->>S: crdt_sync(state_vector)
    S-->>B: missing update + current state_vector
    A->>S: crdt_update(update)
    S->>S: apply + project into workspace snapshot
    S-->>B: crdt_update / broadcast
    B->>B: apply + project page
```

### Where to read

- [`src/server/realtime.rs`](../src/server/realtime.rs),
  [`src/server/web/websocket.rs`](../src/server/web/websocket.rs),
  [`src/server/crdt.rs`](../src/server/crdt.rs).
- [`src/remote/realtime.rs`](../src/remote/realtime.rs) and
  [`src/remote/awareness.rs`](../src/remote/awareness.rs).
- [`tests/realtime.rs`](../tests/realtime.rs) and
  [`tests/crdt.rs`](../tests/crdt.rs).

## 8. CRDT in depth (Yrs/Yjs)

### Problem

If two people edit the same block or page concurrently, naive “last write
wins the whole document” loses edits. CRDTs represent concurrent operations so
replicas with compatible histories can merge without locking each keystroke.
The server still coordinates writes to the durable workspace.

### Mechanism

The project uses **Yrs**, the Rust implementation of the Yjs CRDT ecosystem.
The document model has multiple layers:

| Data | CRDT representation | Merge semantics |
| ---- | ------------------- | --------------- |
| Page title | Y.Text `"title"` | character-level concurrent insertion merge |
| Block text | Y.Text `"block:<id>"` | character-level concurrent insertion merge |
| Block structure | Y.Map entry per block (`BlockStructure`: parent, position, block metadata without children) | map key updates/deletes; deterministic conflict resolution per key |
| Page properties | Y.Map entry per property key | map key updates/deletes |
| Database rows | Y.Map entry per data-source row (`RowRegister`, including explicit `deleted`) | map key updates with explicit tombstone flag |

The server keeps a `CrdtStore` of in-memory Yrs `Doc`s keyed by page id
([`src/server/crdt.rs`](../src/server/crdt.rs)). It seeds a doc from the
current workspace page when first needed, applies updates, merges them, and
projects the result back into the durable `Workspace` page/rows/snapshot. The
desktop uses `CrdtSession` ([`src/ui/crdt.rs`](../src/ui/crdt.rs)) to keep its
own Yrs doc for the active page, produce incremental updates for edits, plan
structural/property/row changes (`plan_page_changes`), and project remote
changes back into the UI page.

Important details:

- **Incremental updates:** local text edits compute a `TextEdit` character
  delta, apply it to Yrs, and encode a diff update against the previous state
  vector. Unchanged text emits no update.
- **Projection is one-way into the snapshot:** Yrs owns merge semantics but the
  REST workspace snapshot is still the durable projection. After a successful
  CRDT update, the server persists the projected workspace snapshot. The
  WebSocket handler broadcasts the merged update to connected sockets; a REST
  CRDT update returns the merged update in its response, and other clients pick
  up changes through their sync/change-feed paths.
- **REST vs CRDT coexistence:** CRDT text updates are used for active typing;
  structural/property/row changes can also be sent as CRDT updates when a diff
  matches a single page; changes that include page tree/metadata/comments or
  fail planning fall back to REST commit paths. REST writes reset/seed the
  affected document. See the mixed-edit example below for a known limit.
- **Explicit tombstone in rows:** Y.Map deletion cannot always distinguish
  “never seen” from “explicitly removed” across replicas, so `RowRegister`
  carries `deleted`.
- **Awareness is not text CRDT:** cursor/selection position is presence state
  keyed by session; it is dropped when stale and not part of durable merges.

### Where to read

- [`tests/crdt.rs`](../tests/crdt.rs):
  `two_clients_converge_and_the_server_projects_the_text`,
  `websocket_crdt_sync_and_update_converge`,
  `structure_registers_project_inserts_moves_and_deletes`,
  `property_registers_project_and_remove_page_properties`,
  `row_registers_project_database_cells_and_explicit_deletion`.
- [`tests/ui_crdt.rs`](../tests/ui_crdt.rs):
  `two_client_sessions_converge`, `local_edit_produces_an_update_and_projects_back`,
  `desktop_structure_and_property_changes_plan_a_crdt_update`,
  `desktop_row_changes_plan_a_crdt_update`,
  `tracked_edit_reports_the_character_delta_for_anchor_rebasing`.
- [`src/crdt_text.rs`](../src/crdt_text.rs) — shared Yrs block-text walk and
  projection used by server and client.
- [`spec/spec-0042-yrs-crdt-merge.md`](../spec/spec-0042-yrs-crdt-merge.md),
  [`spec/spec-0043-client-yrs-and-awareness.md`](../spec/spec-0043-client-yrs-and-awareness.md),
  [`spec/spec-0134-crdt-structure-properties-rows.md`](../spec/spec-0134-crdt-structure-properties-rows.md),
  [`spec/spec-0135-desktop-crdt-operations.md`](../spec/spec-0135-desktop-crdt-operations.md).

### Worked example — one page, two histories

Start with [the server document cache](../src/server/crdt.rs) and
[cluster replay](../src/server/cluster.rs). A page snapshot answers “what
text is visible?” A Yrs state vector describes which operations a replica
has seen. Equal text alone cannot establish a shared operation history.

1. Peer B opens a page. Node A has no in-memory Yrs document for it.
2. A replaces the text through REST with `Rest body`. Without a replacement
   update from A, B reconstructs the page using its existing history.
3. A opens its own document from the snapshot and appends ` plus ws`.
4. B receives the edit. Its reconstructed text and A's original inserts can
   both survive the merge. Processing the replacement immediately still
   produced `Rest bodyRest body plus ws` in the review fixture.

**Exercise.** Compare `paused_node_replays_rest_change_then_crdt_update_without_duplication`
and `origin_without_crdt_document_preserves_peer_history_on_rest_and_workspace_replace`
in [the cluster tests](../tests/cluster.rs). Which node opens the document
before the PATCH? Change only that condition in an isolated fixture. Check
B's visible text, sync an old client, prepend `B ` on B, then reload through
`WorkspaceStore`. The intended value is `B Rest body plus ws`. The
[twelfth review](review-response.md#twelfth-review) observed a duplicated
suffix in shared storage. These combined cases are open regressions.

[ADR-024](adr/adr-024-authoritative-mutation-and-delivery.md) explains why a
transaction can correctly commit an incorrect projection. Trace the decision
to accept a mutation separately from the later delivery of its event.
In [publication](../src/cluster/publication.rs), follow the unpublished
suffix after a failure. In [consumption](../src/cluster/consumption.rs),
identify the last applied sequence. In [recovery](../src/cluster/recovery.rs),
check what keeps a reset pending after a failed reload.

### Limits and trade-offs

- Y.Text preserves concurrent character insertions; concurrent formatting or
  rich-text annotations are not represented as CRDT formatting marks.
- Y.Map keys use deterministic CRDT map semantics (effectively last-writer-wins
  per key by causality); this is different from text insertion merge. Study
  this distinction carefully.
- CRDT documents are cached in memory per page; persistence is via the
  projected snapshot/version history. A server restart rebuilds documents from
  the durable workspace snapshot when a page is first touched.
- The administrative portal (`/` and `/admin`) does not edit documents or use WebSockets; native clients connect to the WebSocket change feed/presence with
ticket authentication, dirty-edit deferral and conflict-safe REST block saves;
full browser CRDT editing remains desktop-only (the desktop uses REST/WS CRDT
worker paths).

### Exercises

- Open `tests/crdt.rs` and manually trace both client docs after applying
  updates in opposite orders. Why is the final text identical?
- Modify one of the two-client tests to edit two different blocks on the same
  page; verify projection and text convergence.
- Write down three scenarios where using `Y.Map` per key has different
  semantics from `Y.Text` (for example, concurrent property updates).
- Simulate a duplicate update: apply the same encoded update twice. Explain
  why the CRDT state does not double-insert text (idempotency).
- In a small throwaway test, seed a page with an emoji/combining character and
  check how comment ranges and CRDT text indices behave.

## 9. Text editing, selections, undo and comment anchors

### Problem

An editor is not just a string. It has blocks, rich-text spans, selections,
undo history, comment anchors and concurrent remote updates.

### Mechanism

- **Blocks:** [`crates/ion-model/src/block.rs`](../crates/ion-model/src/block.rs) defines `Block` as
  copy-on-write `Arc` data with `BlockKind`s (paragraph, heading, lists,
  todo, quote, callout, code, divider, table, toggle, child page, column
  list/column, unsupported). Rich text lives in `rich_text.rs`.
- **Editing commands:** `Command` in [`src/ui/commands.rs`](../src/ui/commands.rs)
  classifies flush/lock behavior and routes via `CommandFamily`; pure helpers
  in `ui/block_selection.rs`, `ui/block_ops.rs` and `ui/edit_queue.rs` handle
  selection stages, split/drop indices and debounced commit plans.
- **Undo/redo:** `ui/undo.rs` uses snapshots for structural commands and
  smaller page/block captures for text bursts, coalescing typing bursts to
  avoid cloning the workspace on every key.
- **Comment anchoring:** `CommentAnchor` stores block id and character
  offsets/ranges. `crates/ion-model/src/text_edit.rs` derives the smallest `TextEdit`
  (`at`, `delete`, `insert`) between old/new text and rebases comment ranges:
  insertion exactly at range start belongs to the range; insertion at range end
  stays outside; covering replacement moves the range to inserted text.
  Comments on other blocks are untouched. The server applies rebasing for REST
  edits and the desktop applies it for local edits and CRDT projections.
- **Unicode:** model edits and comment anchors count Rust `char` values.
  Yrs text operations here use UTF-8 byte offsets. In `Aé🙂B`, the position
  before B is character index 3 and byte offset 7 (1 + 2 + 4). Trace the
  conversion in [desktop CRDT edits](../src/ui/crdt.rs) and [server replacements](../src/server/crdt.rs). A visible grapheme can
  span several scalar values, so test combining marks and emoji sequences.

### Where to read

- [`crates/ion-model/src/text_edit.rs`](../crates/ion-model/src/text_edit.rs) and
  [`tests/comments.rs`](../tests/comments.rs), especially
  `page_and_block_text_edits_rebase_comment_anchors_on_the_server` and
  `comment_anchor_is_validated_against_the_block_text`.
- [`src/ui/crdt.rs`](../src/ui/crdt.rs) — `track_text`, `local_text`,
  `apply_text_edit`, projection and change planning.
- [`spec/spec-0183-anchor-rebase-block-undo-and-async-persistence.md`](../spec/spec-0183-anchor-rebase-block-undo-and-async-persistence.md).

### Questions

- Why does `TextEdit::between` special-case append and backspace paths?
- What happens to a comment anchored to “[2, 4)” when text is inserted at index
  2, at index 4, or replaces the whole range?
- Which layer should rebase anchors: UI, server, CRDT projection or all three?
  How does this code avoid duplicate/inconsistent rebasing?

## 10. Immediate-mode UI with egui/eframe

### Problem

The desktop UI is not a retained DOM tree. It must render a usable, accessible
and responsive document editor with panes, dialogs, menus, drag/drop and
animations while never blocking the frame on storage or network I/O.

### Mechanism

A frame in [`src/ui/app.rs`](../src/ui/app.rs) roughly does:

1. poll background results (remote worker, imports, account, covers, saves,
   catalog publication);
2. copy/clone only when needed and build an immutable-ish `ViewState`;
3. render chrome, sidebar, content and overlays using egui widgets;
4. collect `Command`s for clicks/keys/edits;
5. apply commands through the feature-owned `CommandFamily` handlers;
6. schedule repaint/autoscroll/animations and request screenshots in preview
   mode.

Key egui concepts in this code:

- **IDs and focus:** widgets have stable `egui::Id`s (for example block editor
  IDs, search/popover actions, page action trigger focus restored on Escape).
- **Layout and design tokens:** [`src/ui/constants.rs`](../src/ui/constants.rs)
  centralizes spacing/sizes/radii/font sizes; [`src/ui/palette.rs`](../src/ui/palette.rs)
  centralizes colors/fonts/themes. Architecture tests enforce no literal
  colors in shared widgets.
- **Shared widgets:** `ui/widgets.rs`, `widgets/controls.rs`, `forms.rs`,
  `navigation.rs`, `surfaces.rs`; `dialogs/component_gallery.rs` (debug) is
  an executable gallery for reviewing controls/states.
- **Panels and overlays:** chrome title bar, sidebar tabs/page tree, center
  content, side peek, modal dialogs and anchored popovers all share
  `ViewState` + `Command` boundaries. Render code must not mutate server state
  directly.
- **Performance patterns:** `frame_may_mutate` avoids snapshots on idle/popup
  frames; virtualized sidebar paints only visible clipped rows; content uses
  a height index; search cache is keyed by query and workspace version; emoji
  picker warms fonts/catalog in batches; comments build one cached projection
  per page/data revision.
- **Accessibility and regression tests:** `tests/ui.rs` exercises controls and
  focus via headless egui/accesskit; `tests/visual_matrix.rs` checks geometry
  across locales, themes, scale, resize, Escape focus, save failure and deep
  trees; `--screenshot` plus `ION_OF_NOTES_SHOW` captures visual states.
- **Threading rule:** the UI thread polls channels and never performs file,
  SQLite or blocking HTTP I/O. The remote worker, import parser, persistence
  worker and workspace-operation worker carry heavy work.

### Where to read

- [`src/ui/app.rs`](../src/ui/app.rs), [`src/ui/apply.rs`](../src/ui/apply.rs),
  [`src/ui/commands.rs`](../src/ui/commands.rs), [`src/ui/view.rs`](../src/ui/view.rs).
- [`docs/ui-guidelines.md`](ui-guidelines.md) and
  [`src/ui/constants.rs`](../src/ui/constants.rs).
- [`tests/visual_matrix.rs`](../tests/visual_matrix.rs) and the UI tests in
  [`tests/ui.rs`](../tests/ui.rs).
- [`spec/spec-0257-desktop-visual-regression-matrix.md`](../spec/spec-0257-desktop-visual-regression-matrix.md),
  [`spec/spec-0271-development-component-gallery.md`](../spec/spec-0271-development-component-gallery.md),
  [`spec/spec-0272-desktop-visual-accessibility-matrix.md`](../spec/spec-0272-desktop-visual-accessibility-matrix.md).

### Limits and trade-offs

- egui immediate mode redraws each frame; the project mitigates cost with
  caches, borrowed view data, mutation gating and bounded painting, not by
  turning it into a retained framework.
- Pixel-exact native screenshots are opt-in/manual; headless matrix covers
  geometry/accessibility.
- Device preferences (theme, language, formats, sidebar layout) are stored per
  installation, while workspace settings live in the workspace document.

### Exercises

- Trace a title edit frame from `TextEdit` response to `Command::SetPageTitle`
  to `Client` to save confirmation.
- Add a small pure helper for a new layout metric in `constants.rs` and a test
  in `tests/ui.rs` checking the constants policy.
- Write a headless egui test that opens a popover, resizes the screen, presses
  Escape and asserts focus returns to the trigger.

## 11. Concurrency and responsiveness patterns

The project solves “slow work must not freeze the frame” with explicit worker
threads and bounded queues:

| Worker | Code | What runs there | UI handoff |
| --- | --- | --- | --- |
| Local persistence | `server/persistence/mod.rs` | JSON/SQLite write jobs, full snapshots, flushes | `LocalSave` polls barrier results; catalog publication follows confirmation |
| Remote REST/CRDT | `ui/remote_worker.rs` + `ui/apply/remote.rs` | blocking ureq CRUD, CRDT sync/update, comments, people | command queue + result channel polled each frame |
| Remote WebSocket | `remote/realtime.rs` | tokio current-thread runtime, reconnect, `?since=`, awareness flush | broadcast channel to UI |
| Import parser | `ui/imports.rs` | file/zip/PDF/DOCX/EPUB parsing | result channel + workspace operation |
| Workspace operations | `app/desktop_session.rs` + `ui/workspace_operation.rs` | catalog transition, import commit, persistence checkpoint | exclusive handle transfer through `SessionOwnership`; progress/recovery in transition UI |
| Account mutations | `ui/account_operations.rs` and `ui/apply/server.rs` | password changes, resets and registration | The controller owns immutable submitted values, session identity, duplicate prevention, completion drafts and departure state; close waits for the pending result. |
| Video | `ui/media_operation.rs`, `client/media.rs` and `app/media_staging.rs` | upload, download and private staging | Session ownership determines whether the desktop opens the file. |
| Account/AI/cover jobs | `ui/account.rs`, `ui/apply/ai.rs`, `ui/cover/` | network/HTTP probes and generation | replaceable request slots/receivers owned by session/config |

Backpressure is intentional: queues are bounded; when the remote worker queue
is full, CRDT updates wait in a UI-side pending vector (bounded to 512) and
retry on the next frame instead of blocking. The persistence queue exposes
available slots; editor commits keep diffs pending when capacity is reached.

### Where to read

- [`docs/security/persistence-integrity.md`](security/persistence-integrity.md),
  [`docs/adr/adr-018-desktop-lifecycle.md`](adr/adr-018-desktop-lifecycle.md),
  [`docs/security/security-assurance.md`](security/security-assurance.md).
- [`tests/persistence.rs`](../tests/persistence.rs),
  [`tests/remote.rs`](../tests/remote.rs),
  [`tests/ui.rs`](../tests/ui.rs) (delayed/held storage and workers).

## 12. Spec-Driven and Test-Driven development in this project

### Mechanism

The project treats specifications, tests and documentation as first-class
artifacts:

- `spec/spec-NNNN-*.md` records purpose, evidence, Given/When/Then acceptance
  criteria, planned tests, design and plan checkboxes.
- Tests live only in `tests/` as integration crates (one per module), with
  shared fixtures in `tests/common/mod.rs`; there are no `#[cfg(test)]`
  blocks in `src/`.
- Every spec follows red → green → refactor: tests are written/observed failing
  (or compile failure for module moves) before implementation.
- Architecture tests enforce constraints that linters cannot: no egui in
  model/store, no catalog persistence bypass in UI, transition state separate
  from presentation, shared widget tokens.
- Documentation gates in `tests/docs.rs` validate Markdown links, table column
  counts, Mermaid fences, the module inventory, specification status and review IDs.
- Review rounds are converted into specs with explicit acceptance criteria;
  `docs/review-response.md` tracks each finding, status, spec, tests, commit
  and residual risk.
- Performance work starts with an opt-in benchmark (`tests/perf.rs`) and
  records current/historical results in `docs/engineering/performance-roadmap.md` before
  changing data structures.
- `AGENTS.md` records the working rules for AI/human contributors, including
  “never read the original product”, module boundaries, docs updates and commit
  conventions.

### Where to read

- [`spec/README.md`](../spec/README.md) — lifecycle and index.
- [`docs/contributor-guide.md`](contributor-guide.md) — how to add a feature.
- [`tests/architecture.rs`](../tests/architecture.rs),
  [`tests/docs.rs`](../tests/docs.rs), [`tests/i18n.rs`](../tests/i18n.rs).
- [`docs/review-response.md`](review-response.md) and
  [`docs/review-findings.md`](review-findings.md).
- [`CHANGELOG.md`](../CHANGELOG.md) — chronological spec traceability.

### Useful practice

When reading a complex feature, open these four artifacts together:

1. the spec’s acceptance criteria;
2. the failing-then-passing integration test(s);
3. the implementation module;
4. the current doc section and any review finding that shaped it.

## 13. Clean-room and public API study

The project is an independent clean-room implementation: it studies public
documentation, conceptual behavior, exports owned by the user and the 98
reference pictures + 72 local screenshots; it does not read the original
application, source maps, captures or decompiled code. It does **not** claim
wire compatibility with any third-party service; v2 is our own contract
(version header `Ion-Of-Notes-Version`, `ApiError`, cursors, capabilities).

To study API design and compatibility:

- [`docs/research/clean-room.md`](research/clean-room.md) and
  [`docs/research/api-observations.md`](research/api-observations.md) — evidence levels and
  boundaries.
- [`docs/research/public-api-analysis.md`](research/public-api-analysis.md) — public API
  comparison and v2 roadmap, including why v2 is intentionally additive.
- [`docs/api-contract.md`](api-contract.md) — implemented routes, DTOs,
  status codes, WebSocket messages.
- [`tests/contract.rs`](../tests/contract.rs), [`tests/routes.rs`](../tests/routes.rs),
  [`tests/web.rs`](../tests/web.rs).

A useful exercise is to pick one v2 resource and write a compatibility matrix:
request payload, response shape, pagination behavior, error taxonomy, auth and
rate-limit behavior; then verify each entry against those tests.

## 14. Study plan

The consolidated twelve-week plan, reading method and writing topics live in
[Section 23](#23-study-programme-and-engineering-practice).

## 16. Distributed correctness lessons (thirteenth review)

### 16.1 Atomicity is not fencing

A transaction makes a write all-or-nothing; it does not prove the writer still
owns the right to make that write. Leases have two separate boundaries:
acquiring a lease and the durable transaction accepting a mutation. Both matter.
An expired node can continue executing after another node takes over, so the
accepting transaction must validate the active lease token (fencing) and the
expected durable revisions before commit. Coordinator-level assertions are not
enough. See `src/store/postgres/fencing.rs::validate_cluster_write_start` and
`validate_cluster_write_commit`, and the lock-delayed server regression in
`tests/multi_node_postgres/`.

### 16.2 Snapshots are a transaction property

A single database connection is not a coherent read snapshot. Reading workspace
metadata, pages, blocks and collaboration history in separate statements under
READ COMMITTED can combine two commits. A repeatable-read transaction (or one
combined snapshot method) fixes the read side, while the writer transaction
enforces the ownership side. Compare `read_workspace`/`read_collab` and the
blocked-reader test in `tests/multi_node_postgres/`.

### 16.3 Ownership generations are lifetimes

Deleting a lease row on release resets its generation and makes an old delayed
release indistinguishable from the current owner. Keep generation history
(either a retained row or a monotonic sequence/token) and reject stale renew,
release or result application. Timeouts cover every blocking stage: pool
checkout, lock acquisition, database connect and final validation. Use a
monotonic local clock for deadlines and the shared database clock for lease
expiry decisions so clock skew cannot change ownership.

### 16.4 Initialization, retention and test gates

Concurrent first startup should serialize through a database transaction and
advisory lock so every node returns the same workspace and collaboration state.
Event subscriptions must surface history gaps explicitly, and durable
deduplication identities must outlive retained event rows. Integration tests
that return early without an external service must be explicitly distinguished
from executed verification: require-mode environment variables turn missing
configuration into a failure.

### 16.5 Incremental writes and migration compatibility

Rewriting every page/block for a one-row edit increases lock duration and WAL;
compute a diff and write only changed rows, keeping unchanged row metadata
observable in tests. Additive schema migrations should remain compatible with
still-running previous versions, and old binaries must fail closed on newer
schemas; rehearse the previous image and the new image together with a clear
documented replacement order.

### Where to read and practice

- [`src/cluster/postgres/`](../src/cluster/postgres/mod.rs),
  [`src/store/postgres/`](../src/store/postgres/mod.rs),
  [`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs),
  [`src/server/cluster.rs`](../src/server/cluster.rs).
- [`tests/multi_node_postgres/`](../tests/multi_node_postgres/main.rs) — stale
  writer, torn snapshot, worker generation, deadline, concurrent init,
  subscription reset, publication retention and incremental-write tests.
- [distributed-systems-correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md)
  and [review ledger](review-response.md#thirteenth-review).
- Exercise: force a lease to expire while a writer is blocked on a row lock,
  then prove the final stored data contains exactly the acknowledged writes.

## 17. Combined-guarantee lessons (fourteenth review)

### 17.1 Migration must resume unfinished operations

A schema migration is not complete just because new tables exist. Initialize
the previous schema with outstanding work (a retained event plus an
unacknowledged publication row) and verify the new version resumes it without
duplicating events or consuming a sequence; also simulate a previous-version
node publishing *after* the new schema is installed, and replace a node while
its old-schema write is blocked on a row lock so the killed writer rolls back.
Compare `src/store/postgres/migrations.rs` schema v9/v10/v11 migrations,
`PostgresSharedAdapters::publish_envelope` retained-event discovery, and the
HTTP rehearsal in `scripts/powershell/smoke-rolling-migration.ps1` (specs 485, 496, 501).

### 17.2 Two isolation boundaries are not one

A startup advisory lock serialized empty-database initialization, but reading
existing workspace metadata and pages in one READ COMMITTED transaction could
still mix commits. Separate the lock-holding seed transaction from a fresh
repeatable-read snapshot transaction so the snapshot is established after any
initialization wait. Compare `initialize_or_load_snapshot` and the
blocked-writer active-mutation test (spec 486).

### 17.3 A valid lease does not make revision checks atomic

Fencing proves ownership; it does not serialize two operations using the same
valid owner token. Lock the authoritative workspace and collaboration rows in
fixed order before comparing expected revisions so a waiting writer observes
the winner's commit and is rejected. Compare `validate_cluster_write_start`
and the same-lease concurrent write test (spec 487).

### 17.4 Read authoritative time after blocking, not before

Database `clock_timestamp()` is authoritative only if evaluated after the row
lock wait. Lease acquisition, worker renewal and claim all moved time reads
after `FOR UPDATE`; a timestamp captured before a block can calculate an
already-expired TTL or revive expired ownership. Compare the post-lock lease and
worker tests (specs 488-489).

### 17.5 Success and timely completion are separate assertions

A correct result returned after four times the caller's timeout still violates
the timeout contract. Apply the monotonic deadline as transaction-local
`lock_timeout` and `statement_timeout`, pass remaining budget to pool
connection creation, bound cleanup, and test both elapsed time and the returned
state. Compare `apply_acquire_deadline`, `Pool::with_deadline_factory` and the
row-lock timeout test (spec 490).

### 17.6 Controlled interleavings beat scheduler assumptions

Remote departure tests advanced egui time by 0.5 s per rendered frame, so fast
frame loops hit a 30 s deadline before real HTTP completed. Advance simulated
time explicitly, separate rendering from time, hold network gates, and expose
a `DeparturePendingReason` derived from the existing readiness checks. For
event subscriptions, start from an explicit known cursor to create a
deterministic retained-history gap. Compare `tests/remote.rs` (spec 491) and
`PostgresSharedAdapters::subscribe_from` in spec 492.

### 17.7 Identity retention needs a pending-aware contract

Bounding durable publication deduplication by event retention or deleting
identities by age alone can reintroduce duplicate/lost ambiguity. Store
identities separately with timestamps, prune lazily while protecting any
identity with a pending publication row, bound in-memory maps by time and
count, and document the retry horizon (ADR-026, spec 494).

### 17.8 Measure before changing structural persistence

Scoped page/block writes keep normal edits proportional to affected rows, but
full structural replacements still scan and serialize the workspace. The
opt-in PostgreSQL matrix measures WAL, database growth, heap blocks, scans, row
changes, allocation and latency across small through very-large fixtures so any
future `WorkspaceChanges` contract has a baseline. Compare
`tests/postgres_perf.rs` and `docs/engineering/performance-roadmap.md` (specs 493, 495).
Later measurements and contracts: copy-on-write `Workspace::changes_since`
feeds `ClusterWriteScope::Pages` so structural page edits persist only changed
and removed pages; schema v11 caches `collab_versions.snapshot_sha256` so
history validation stops transferring and parsing every stored snapshot; the
CRDT matrix separates Yrs generation encoding from PostgreSQL document
hydration; spec 504 corrected its fixture dimensions and made authoritative
replacement delta-only (specs 499-504).

### 17.9 A blocked writer must be killed before its lock releases

A migration rehearsal that only tests idle old nodes misses in-flight
mutations. Hold a row lock from an independent connection, observe a real
old-node PATCH waiting on `pg_stat_activity` (`wait_event_type = 'Lock'`),
replace/kill that node, expire its stale lease, then prove the distinctive
blocked value never committed and the confirmed value survives (spec 501).

### 17.10 Validate history by identity, but keep old-node fallback

Caching a snapshot digest in a new nullable column makes ordinary history
writes check metadata + hash instead of moving every retained snapshot, but
the old schema's NULL digest must fall back to SQL SHA-256 during rolling
upgrade, and a same-key/same-metadata different-snapshot write must still
conflict. Compare `write_collab` in `src/store/postgres/collaboration.rs` and
`tests/common/history_contract.rs` (spec 500).

### 17.11 Stage bulk snapshots server-side and keep JSON bytes stable

Writing one SQL statement per block is slow for imports/seeds, while moving
every existing JSON row to Rust to diff a snapshot amplifies allocation. Stage
desired rows through COPY into transaction-local tables and let PostgreSQL
compute unchanged/changed/removed rows. Keep the stored block projection
byte-identical to model serialization (field order and `skip_serializing_if`
attributes) so rolling nodes still compare equal rows and untouched timestamps
stay stable. Also separate fixture construction from database timing in
benchmarks: a quadratic fixture can masquerade as persistence cost. Compare
`stage_desired_rows`, `StoredBlockJson`, `write_all_pages` tests in
`tests/multi_node_postgres/` and `tests/postgres_perf.rs` (spec 503).

### 17.12 Authoritative CRDT generations append deltas, not the whole page

A generation document preserves old operations for stale-client convergence,
but re-removing/reinserting unchanged title, text, structure, properties and
rows on every REST edit makes every replacement re-encode the whole page and
grows state on repeated edits. Diff maps and text against current entries and
only append changed/removed content; keep the changed-content tests and assert
the full-state length stays bounded. Always assert benchmark fixture dimensions
(`pages * blocks_per_page`) explicitly so a parameter misunderstanding cannot
look like an optimization target. Compare `replace_page_snapshot` in
`src/server/crdt.rs`, `tests/crdt.rs` and the corrected matrix in
`tests/postgres_perf.rs` (spec 504).

### Where to read and practice

- [`src/store/postgres/`](../src/store/postgres/mod.rs) (`initialize_or_load_snapshot`,
  schema migrations, scoped writers, collaboration history), [`src/cluster/postgres/`](../src/cluster/postgres/mod.rs)
  (publish discovery/retention, post-lock time, deadlines), [`src/cluster/mod.rs`](../src/cluster/mod.rs)
  (`ClusterWriteScope`), [`src/store.rs`](../src/store.rs) (scoped store port).
- [`tests/multi_node_postgres/`](../tests/multi_node_postgres/main.rs) — legacy
  publication recovery, active-writer initialization, same-lease races,
  post-lock lease/worker time, row-lock timeout, deterministic subscription
  reset, retention pruning and scoped writes.
- [`tests/remote.rs`](../tests/remote.rs) — explicit clock and pending-reason
  departure tests; [`tests/postgres_perf.rs`](../tests/postgres_perf.rs) —
  amplification matrix.
- [distributed-systems-correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md),
  [ADR-026](adr/adr-026-publication-identity-retention.md) and
  [review ledger](review-response.md#fourteenth-comprehensive-review-r14-01-through-r14-12).
- Exercise: insert a pending publication with a retained event, upgrade the
  schema, then verify an ordinary HTTP request acknowledges it without
  changing `last_seq`; repeat with a row-lock wait longer than a lease TTL.

## 18. Fifteenth-review lessons: ownership timing, schema defaults and end-to-end measurement

### 18.1 An ownership time read after a row lock is not the last timing point

Workspace and worker leases now compute expiry inside the SQL ownership write
using execution-time `clock_timestamp()` and revalidate authoritative time
after commit. A table lock can delay the INSERT/UPDATE after the row lock was
acquired; sampling time before that wait returns expired ownership. Test
delayed INSERT, delayed UPDATE, expired caller deadlines and immediate fenced
use of the returned lease. Compare `src/cluster/postgres/ownership.rs`,
`leases.rs`, `workers.rs` and the delayed-write tests in
`tests/multi_node_postgres/` (specs 505-506, 516, 519).

### 18.2 Previous writers must be tested against database defaults and triggers

An additive migration is only rolling-compatible if the previous writer's
original statement shape gets valid semantic values. Schema v12 defaults and
repairs `recorded_at_ms`; schema v13 registers publication identities from
`cluster_events` INSERTs so eviction cannot lose a pending sequence even when an
old node never touches the identity table. Compare
`src/store/postgres/migrations.rs` v12-v14, ADR-026 and the old-writer/eviction/
interrupted-publication tests (specs 507-508, 518, 523). Remember: an old
binary still fails closed when restarted against a newer schema.

### 18.3 Discontinuities have two directions

Cursor before retained history and cursor ahead of the latest authoritative
sequence both require an explicit reset; returning "current" for an ahead
cursor hides restored history. PostgreSQL and in-memory `resume`, subscription
reset/resume and `ClusterEventProgress::Ahead` cover both directions, and
subscription initialization propagates sequence-lookup failures instead of
silently using zero. Compare `src/cluster/postgres/events.rs`,
`src/cluster/consumption.rs` and specs 509, 515.

### 18.4 Effective optimization needs the complete operation in view

An 18.9 ms adapter edit does not make an 18.9 ms clustered request. Measure
complete `WorkspaceServer::handle` paths (sequential/alternating/read/CRDT) and
reuse coherent projections only when lightweight authoritative
version+marker checks match; a marker is needed because share/member edits may
not bump a document version. Alternating nodes still reload the complete
snapshot when revisions differ. Compare `tests/postgres_perf.rs`,
`src/store.rs::ClusterRevisions`, `src/server/cluster.rs` and specs 510-511.

### 18.5 Allocation wins and latency trade-offs need phase breakdowns

Spec 503 cut full-snapshot allocation 7.4x but increased isolated COPY
replacement duration. Instrumenting phases showed block serialization+COPY is
~94% of the write, while DDL/upsert/delete are small. Always assert benchmark
fixture cardinality (a CRDT fixture bug inflated 5,000 blocks to 500,000) and
keep public operation time and allocation both visible. Compare specs 503, 504,
510, 513 and 514; the skill references cover fixture validation and measurement
levels.

## 19. Sixteenth-review lessons: projection provenance, rejected operations and equivalent measurements

### 19.1 A snapshot is not current because a later marker read says so

A projection cache is safe only when its snapshot and authoritative revision
markers come from the same read unit. PostgreSQL returns workspace,
collaboration and markers from one repeatable-read transaction, and successful
fenced writes return the exact revisions committed by that write transaction.
A legacy fallback that loads a snapshot separately must not cache markers
afterward. Compare `ClusterDocumentStore::load_cluster_projection`,
`PostgresStore::load_cluster_projection`, `src/server/cluster.rs` and spec 524.

### 19.2 Same logical version does not mean same state

Sharing, invitation, account, browser-push and outbox edits can change
collaboration metadata without changing domain counters. Every persistent
collaboration mutation must advance the authoritative collaboration generation;
the PostgreSQL fence rejects divergent metadata that reuses the stored
version, while identical retries and workspace-only writes with unchanged
collaboration metadata remain valid. Compare
`WorkspaceServer::advance_collab_generation`, `write_collab` in
`src/store/postgres/collaboration.rs` and spec 525.

### 19.3 Rejected mutations must not survive in memory

Mutating live server state before persistence lets a failed operation survive
in memory and become durable on the next unrelated write. Build a cloned
candidate, persist it, and install it only after durable success; webhook
outbox transitions follow the same rule. Test the full failure -> read ->
unrelated successful write -> fresh-node restart sequence across membership,
sharing, account, comment, workspace and CRDT paths. Compare
`commit_collab_candidate`, `tests/cluster.rs` and specs 526/528.

### 19.4 Failed or uncertain persistence requires recovery, not cache reuse

Invalidate the cached projection and require a coherent authoritative reload
after any failed or uncertain clustered persistence attempt. While recovery
is unavailable, fail closed with 503 instead of serving cached or mutated
local state; a successful coherent load clears the requirement. Compare
`require_cluster_recovery`, `finish_cluster_recovery`, `reload_after_failure`
and spec 527.

### 19.5 Bound ordinary cleanup; commit maintenance batches separately

An ordinary publish transaction must not delete an unbounded expired-identity
backlog; use a small pending-aware `LIMIT` batch. Maintenance sweeps loop in
independently committed batches with per-workspace and all-workspace admin
budgets, proving with a row lock that earlier batches committed while a later
batch waits. Compare `delete_expired_publication_identities`,
`prune_expired_publications_with_budget` and specs 529/530.

### 19.6 The post-commit clock read still consumes the deadline

Deadline-aware ownership validation must include the post-commit authoritative
time read: run it in a transaction with the remaining budget as lock/
statement timeouts, recheck elapsed time after the read and commit, and clean
up the ownership row on timeout, expiry or error before returning. Worker
claim/renew expose explicit timeout variants and follow the same rule. Use a
deterministic delayed-validation hook to prove elapsed time and durable
cleanup. Compare `db_now_ms_bounded`, `leases.rs`, `workers.rs` and spec 531.

### 19.7 Optimizations need equivalent, asserted workloads

Separate warm reads, cold reads, peer-invalidated reads and failed-write
recovery; assert their projection-load counts (zero for warm, exactly one per
cold/peer/recovery). Separate incremental CRDT edits (encoded against the
previous state vector) from full-state updates and print payload bytes.
Require at least 20 samples per workload with nearest-rank percentiles so p95
is not the maximum of a tiny sample, and assert fixture cardinality, applied
titles and exact final stored/projected CRDT text. Compare `BenchmarkStore`,
`percentile`, the clustered matrix in `tests/postgres_perf.rs` and specs
532-535.

### Where to read and practice

- [`src/store.rs`](../src/store.rs) (`ClusterProjectionSnapshot`,
  `persist_cluster_documents_fenced_scoped_revisions`),
  [`src/store/postgres/snapshots.rs`](../src/store/postgres/snapshots.rs),
  [`src/store/postgres/cluster_documents.rs`](../src/store/postgres/cluster_documents.rs)
  and [`src/server/persistence/mod.rs`](../src/server/persistence/mod.rs).
- [`src/cluster/postgres/database_time.rs`](../src/cluster/postgres/database_time.rs),
  [`leases.rs`](../src/cluster/postgres/leases.rs),
  [`workers.rs`](../src/cluster/postgres/workers.rs) and
  [`mod.rs`](../src/cluster/postgres/mod.rs) for post-commit deadlines and
  bounded retention cleanup.
- [`tests/cluster.rs`](../tests/cluster.rs) - coherent projection race,
  rejected mutation isolation/matrix, mandatory recovery and webhook outbox
  failures; [`tests/multi_node_postgres/`](../tests/multi_node_postgres/main.rs) -
  same-version collaboration rejection, cross-node matrix, bounded cleanup,
  budgeted independently committed batches and delayed post-commit ownership
  cleanup.
- [`tests/postgres_perf.rs`](../tests/postgres_perf.rs) - workload separation,
  incremental vs full-state CRDT, fixture/final-content/load-count assertions
  and nearest-rank percentile regression.
- [distributed-systems-correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md),
  [performance-engineering skill](../.agents/skills/performance-engineering/SKILL.md)
  and [review ledger](review-response.md#current-open-findings).
- Exercise: commit a peer membership change while another node loads its
  projection, issue an unrelated write from the stale node, then repeat the
  same node after an injected post-commit validation delay and verify the
  ownership row is cleared within the caller budget.

## 20. Seventeenth-review lessons: compensation identity, bounded cleanup and maintenance budgets

### 20.1 A generation is not an operation identity

One ownership generation can contain several renewals. A delayed cleanup from
an older failed renewal used only the generation, so it could clear a newer
successful renewal's row. `JobLease` now carries `renewal_revision`: claim and
takeover start at 0, every successful renewal increments it in the same UPDATE
that returns the committed revision, and cleanup/release match job, owner,
generation and revision exactly. Schema v15 adds
`cluster_worker_leases.renewal_revision BIGINT NOT NULL DEFAULT 0`, preserving
old-writer inserts through the default. The digest worker keeps the renewed
lease it receives before completing. Compare `workers.rs`, schema migration
v15 and the delayed revision-1 timeout regression in specs 539-541.

### 20.2 Compensation needs its own budget and explicit outcome

Cleanup after a timeout is a second operation; it must neither hang behind a
row lock nor replace the primary error. The shared contract in
`src/cluster/postgres/ownership.rs` gives cleanup its own 50 ms pool checkout,
10 ms lock and 25 ms statement budget, records `CleanupOutcome`
(`Cleared`, `AlreadySuperseded`, `AlreadyExpired`, `Deferred`, `Uncertain`),
logs failures and exposes `OwnershipCleanupMetrics` while returning the primary
operation error. Worker cleanup and workspace release share the contract.
Compare `ownership.rs`, `workers.rs`, `leases.rs` and specs 542, 544.

### 20.3 Uncertain workspace cleanup must be recoverable by exact token

If post-commit validation or deadline rejection cannot immediately clear the
workspace ownership row it wrote, the durable lease can remain active while
the caller receives an error. Enqueue the exact workspace/node/token tuple in a
bounded deduplicated deferred queue (max 64), retry through
`retry_deferred_ownership_cleanups()` and maintenance, expose pending/recovered
metrics and rely on the lease TTL as the final safeguard. The row-lock
acquisition matrix proves deferred ownership becomes observable and is cleared
when contention releases. Compare `leases.rs`, `retry_deferred_ownership_cleanups`,
specs 543-544.

### 20.4 Maintenance discovery and termination are separate from row limits

`SELECT DISTINCT workspace_id` loaded every workspace before applying a row
budget. Maintenance now discovers only eligible workspaces (expired identities
not protected by pending publication rows) through deterministic keyset pages
with a lookahead for `has_more`, returning a resumable cursor and progress.
Limit deleted rows, scanned workspaces, committed batches and elapsed time
independently; apply the remaining deadline as transaction-local lock/statement
timeouts, stop cleanly on timeout, and keep the cursor before a workspace whose
row budget was not exhausted. Startup maintenance uses a bounded 1-second
budget and logs incomplete progress. Compare `PublicationMaintenanceBudget`,
`prune_expired_publications_all_budgeted_from`, `tests/multi_node_postgres/retention.rs`
and specs 545-547.

### 20.5 Timing tests and gates must preserve the evidence

A deadline test that allows a 120 ms timeout to take up to 900 ms hides which
property failed. Split late rejection, bounded completion after cleanup and
contended cleanup into separate assertions bounded by the diagnostic delay plus
the cleanup budget. Keep each test gate's complete output under
`target/gate-logs/`, print the path on failure, and check whitespace across
the committed range with `git diff --check <merge-base>`; checking only the
working tree misses whitespace already committed. The PostgreSQL suite now
lives in `tests/multi_node_postgres/` modules, and the opt-in `worker_lock`
benchmark measures how long worker claim/renew/release holds the shared server
mutex (healthy cycle p95 ~31.6 ms; contended renewal held it ~155 ms while a
waiter blocked ~112 ms in the diagnostic run). Compare specs 548-551.

### Where to read and practice

- [`src/cluster/workers.rs`](../src/cluster/workers.rs),
  [`src/cluster/postgres/workers.rs`](../src/cluster/postgres/workers.rs),
  [`leases.rs`](../src/cluster/postgres/leases.rs) and
  [`ownership.rs`](../src/cluster/postgres/ownership.rs).
- [`src/cluster/postgres/mod.rs`](../src/cluster/postgres/mod.rs) for cleanup
  metrics, the deferred queue and publication maintenance budgets.
- [`tests/multi_node_postgres/`](../tests/multi_node_postgres/main.rs) -
  coordination, persistence, migrations, retention and ownership modules;
  [`tests/postgres_perf.rs`](../tests/postgres_perf.rs) - `worker_lock`
  benchmark; [`scripts/powershell/check-whitespace.ps1`](../scripts/powershell/check-whitespace.ps1)
  and [`tests/docs.rs`](../tests/docs.rs) - committed-range gate checks.
- [distributed-systems-correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md),
  [specs 539-554](../spec/README.md), [performance roadmap section 4.11](engineering/performance-roadmap.md)
  and [review ledger](review-response.md#current-open-findings).
- Exercise: hold a row lock on a claimed worker lease, trigger a timed-out
  renewal that commits a higher `renewal_revision`, release the lock, verify
  the stale compensation is inert, then repeat with a held workspace lease and
  verify deferred cleanup recovery.

## 21. Closing residuals: lock-free coordination, durable compensation and scheduled maintenance

### 21.1 Worker lease coordination outside the shared server mutex

The first residual after the seventeenth review was that worker lease claim,
renewal and release still ran while holding `Mutex<WorkspaceServer>`, so a
slow PostgreSQL coordination call could delay HTTP requests. `ClusterWiring`
is a cloneable bundle of shared adapter handles and node id; workers clone it
from a short locked section, drop the lock and call `claim_worker`,
`renew_worker` or `release_worker` directly. The webhook worker claims before
preparing deliveries and renews outside the lock before applying results; the
digest worker lists deterministic lease candidates from a snapshot, preclaims
outside the lock and hands the lease to `claim_digest_with_lease`, which
validates exact job/owner identity after the guarded authoritative reload; the
browser-push worker follows the same claim-remove-release pattern. The gated
coordinator regression proves the server mutex remains acquirable while a
claim blocks, and the `worker_lock` benchmark reports a 0.00 ms waiter block
while coordination is blocked on a database row lock. Compare specs 555 and
`ClusterWiring`/`WorkspaceServer::cluster_wiring`.

### 21.2 Durable deferred cleanup across restart (schema v16)

Keeping uncertain workspace compensation only in a process-local queue lost
recovery after a restart. Schema v16 adds
`cluster_deferred_ownership_cleanups(workspace_id, node_id, token,
recorded_at_ms)` with primary key `(workspace_id, token)`. A failed immediate
cleanup still enqueues locally and persists the exact operation tuple deduped;
inserts trim to the 64-entry bound. Retry loads durable rows into the bounded
queue, deletes each row after exact token cleanup and records recovered
metrics. A fresh adapter with an empty process queue can therefore clear the
durable row after contention clears. Compare `ownership.rs`, migration v16 and
specs 556-557.

### 21.3 Periodic resumable cluster maintenance

Maintenance had only startup and explicit admin entry points. The
`ClusterMaintenance` trait returns a bounded slice report with deferred cleanup
count, deleted publication count, next workspace cursor and `has_more`. The
PostgreSQL adapter resolves deferred cleanups and runs budgeted publication
pruning from the supplied cursor. PostgreSQL server composition attaches the
adapter, and `router_with_server` spawns a background task that briefly clones
the handle under the server lock, runs the slice on the blocking pool outside
the lock, logs errors for retry and resumes the cursor while work remains. The
interval defaults to 60 s and can be configured with
`ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS` or an explicit attachment
interval for tests. Compare specs 557, `tests/web.rs` scheduler regression and
tests/multi_node_postgres/ownership.rs maintenance-applicability regression.

### 21.4 Recorded schema 6→16 Docker rolling rehearsal

The final residual was operational evidence for the new schema. The rolling
migration rehearsal built schema 6 nodes from `b3c920e` and current schema 16
nodes from commit `850af42`, upgraded one node at a time, verified legacy and
late pending-publication recovery, mixed-version writes/media/CRDT,
blocked-write rollback during replacement and the old-image fail-closed guard
(`database schema version 16 is newer than supported version 6`). PostgreSQL
16.16, Redis 7.4.12 and artifact `target/rolling-migration/summary.json`
record the passing run. Compare specs 558, 496, 501 and `docs/operations/multi-node.md`.

### Where to read and practice

- [`src/cluster/mod.rs`](../src/cluster/mod.rs),
  [`src/server/cluster.rs`](../src/server/cluster.rs) and
  [`src/server/web/mod.rs`](../src/server/web/mod.rs) for outside-mutex worker
  coordination and the background maintenance task.
- [`src/cluster/postgres/ownership.rs`](../src/cluster/postgres/ownership.rs),
  [`src/cluster/postgres/mod.rs`](../src/cluster/postgres/mod.rs),
  [`src/store/postgres/migrations.rs`](../src/store/postgres/migrations.rs) for
  durable deferred cleanup and `ClusterMaintenance`.
- [`tests/cluster.rs`](../tests/cluster.rs),
  [`tests/web.rs`](../tests/web.rs) and
  [`tests/multi_node_postgres/ownership.rs`](../tests/multi_node_postgres/ownership.rs)
  for gated coordination, scheduler resumption, restart recovery and
  maintenance-slice regressions.
- [Specs 555-558](../spec/README.md),
  [performance roadmap section 4.11](engineering/performance-roadmap.md) and
  [current open findings](review-response.md#current-open-findings).
- Exercise: block a worker renewal in a gated coordinator and observe a
  server request acquire the mutex; then create a deferred cleanup row, drop
  the adapter, create a new one and run `retry_deferred_ownership_cleanups` to
  verify durable recovery.

## 22. Closing the live performance residuals: page deltas, baseline COPY reuse and in-place CRDT updates

### 22.1 Page-marker delta projections instead of full alternating reloads

A cached coherent projection knows authoritative workspace/collaboration
revisions and a page marker map. PostgreSQL's marker is computed from the page
JSON/position and a deterministic aggregate of each block's id, parent,
position and JSON digest, so unrelated row rewrites cannot invalidate a page.
When the aggregate revision changes, `load_cluster_projection_delta` runs one
repeatable-read transaction that returns metadata, page order, only changed or
added pages with their block trees, removed page ids and collaboration only if
its marker changed. `WorkspaceServer` applies the delta atomically, updates its
persisted-workspace baseline and marker cache, and invalidates markers for
locally written page scopes so the next peer switch reloads only that page.
SQLite computes equivalent transaction-local content markers and selective page
deltas. Shipped PostgreSQL and SQLite adapters both implement markers; custom
adapters that opt out of marker methods or return inconsistent deltas fall back
to one coherent snapshot. Compare specs 559-561 and `src/server/cluster.rs`.

### 22.2 Baseline-aware full-snapshot COPY staging

Blocks are copy-on-write `Arc` payloads. On a full-snapshot write the server
passes the last persisted workspace as a baseline; PostgreSQL stages `NULL`
JSON for blocks whose stored content matches the baseline block
(`Block::shares_payload` fast path plus `Block::same_stored_payload`, ignoring
children stored in separate rows) and joins the existing `workspace_blocks`
row to reuse its bytes while still updating moved parent/page/position columns.
Changed or genuinely new blocks serialize normally; a reparsed workspace with
new `Arc` payloads still reuses equal stored rows. Scoped page/block writes
receive the same baseline and reuse unchanged row JSON without serialization;
SQLite page/block and full writes diff against existing stored blocks and
update only location columns for moved rows, so only genuinely new or changed
blocks serialize once. Compare `write_all_pages_with_baseline`,
`write_page_scoped`, SQLite `write_page_blocks_tree` and the large
amplification rerun (specs 559, 562, 564).

### 22.3 In-place CRDT generation updates and checkpoint reset protocol

Each stored CRDT document records whether any client or persisted state has
observed it (`preserve_history`) and whether it is already a generation
document. Unobserved lazy seeds and existing generation documents apply
authoritative replacements in place under the same client id with monotonic
clocks, eliminating the full Yrs history encode/decode copy. A lazily seeded
document that a client already synchronized moves once to a fresh generation
client id so stale clients converge without duplicate baseline items. Changes
are delta-only; repeated replacements keep allocation/state growth bounded by
actual edits rather than complete history copies. When retained operations since
the last checkpoint exceed the configured budget (default 4,096), a fresh
compact checkpoint is built deterministically with an incremented metadata
generation and baseline; detailed sync/update outcomes carry
`generation`/`reset_required`, stale-generation updates are rejected, and
`CrdtReset` broadcasts make connected/peer clients rebuild from the reset
snapshot; the desktop recovery path calls `CrdtSession::rebase_after_reset` to
reapply offline local block text edits onto the reset page (local text wins
same-block conflicts) and dispatches those edits with the new generation
(spec 566). Compare `CrdtStore`, `build_checkpoint_doc`, the CRDT
convergence/checkpoint suite and cluster propagation regression (specs 559,
563, 566).

### 22.4 Larger benchmark evidence and remaining boundaries

The rerun clustered matrix separates warm reads, cold loads, peer-invalidated
delta reads, mandatory recovery full loads, sequential writes, alternating
writes and incremental/full-state CRDT updates, asserting zero delta/full-load
mismatches. The amplification matrix demonstrates the large full replacement
with baseline reuse, while CRDT generation timing shows the in-place path.
Exact diagnostic runs are recorded in `docs/engineering/performance-roadmap.md` section 21.
PostgreSQL, SQLite and the deterministic cluster harness implement
page-marker deltas (specs 559, 561, 565); external custom adapters that opt out
retain a tested coherent-snapshot fallback. Genuinely changed/new blocks still
serialize once (specs 562, 564); stale-generation clients rebase offline block
text edits onto the checkpoint snapshot (specs 563, 566), while offline
non-text structural/property/row edits resolve to the authoritative checkpoint.
Compare specs 559-566.

### Where to read and practice

- [`src/store.rs`](../src/store.rs),
  [`src/store/postgres/snapshots.rs`](../src/store/postgres/snapshots.rs),
  [`workspace.rs`](../src/store/postgres/workspace.rs) and
  [`src/server/cluster.rs`](../src/server/cluster.rs) for delta projections and
  baseline COPY reuse.
- [`src/server/crdt.rs`](../src/server/crdt.rs) and
  [`tests/crdt.rs`](../tests/crdt.rs) for in-place generations and convergence.
- [`tests/multi_node_postgres/persistence.rs`](../tests/multi_node_postgres/persistence.rs)
  and [`tests/postgres_perf.rs`](../tests/postgres_perf.rs) for delta/COPY
  regressions and larger benchmark matrices.
- [Specs 559-560](../spec/README.md),
  [performance roadmap](engineering/performance-roadmap.md) and
  [current open findings](review-response.md#current-open-findings).
- Exercise: edit one page on node B and inspect the delta loaded by node A
  (one changed page, zero full loads); then write a cloned workspace full
  snapshot and observe unchanged block rows keep their JSON bytes.

## 15. Quick file map

| Question | Start here |
| -------- | ---------- |
| How are client calls abstracted? | [`src/client/mod.rs`](../src/client/mod.rs), [`src/server.rs`](../src/server.rs) |
| How do I recover uploads as well as SQLite data? | [Bundle publication](../src/ops/workspace_bundle.rs), [restore tests](../tests/release.rs), [operator commands](operations/deployment.md) |
| How does a desktop session remember its token? | [Session metadata](../src/remote/session.rs), [native and fallback stores](../src/credential_store.rs) |
| Where are active risks recorded? | [Current open findings](review-response.md#current-open-findings), [multi-node readiness](operations/multi-node.md) |
| How do cleanup identity, recovery and maintenance budgets work? | [Section 20](#20-seventeenth-review-lessons-compensation-identity-bounded-cleanup-and-maintenance-budgets), [`ownership.rs`](../src/cluster/postgres/ownership.rs), [spec 542](../spec/spec-0542-shared-bounded-ownership-cleanup.md) |
| How are the residual coordination, durable cleanup and maintenance items closed? | [Section 21](#21-closing-residuals-lock-free-coordination-durable-compensation-and-scheduled-maintenance), [specs 555-558](../spec/README.md) |
| How are the live performance residuals (deltas, COPY, CRDT generations) closed? | [Section 22](#22-closing-the-live-performance-residuals-page-deltas-baseline-copy-reuse-and-in-place-crdt-updates), [specs 559-560](../spec/README.md) |
| How is persistence injected? | [`src/app.rs`](../src/app.rs), [`src/store.rs`](../src/store.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs) |
| How does the server handle HTTP? | [`src/server/web/`](../src/server/web/mod.rs), [`src/server/routes/`](../src/server/routes.rs) |
| How does CRDT sync work? | [`src/server/crdt.rs`](../src/server/crdt.rs), [`src/ui/crdt.rs`](../src/ui/crdt.rs), [`tests/crdt.rs`](../tests/crdt.rs) |
| How does WebSocket/reconnect work? | [`src/server/realtime.rs`](../src/server/realtime.rs), [`src/remote/realtime.rs`](../src/remote/realtime.rs), [`tests/realtime.rs`](../tests/realtime.rs) |
| How does the desktop render and handle input? | [`src/ui/app.rs`](../src/ui/app.rs), [`src/ui/render/`](../src/ui/render.rs), [`src/ui/apply/`](../src/ui/apply.rs) |
| How are recovery/transitions modeled? | [`src/ui/transition/`](../src/ui/transition/mod.rs), [`tests/ui.rs`](../tests/ui.rs) |
| How are anchors/comments rebased? | [`crates/ion-model/src/text_edit.rs`](../crates/ion-model/src/text_edit.rs), [`tests/comments.rs`](../tests/comments.rs) |
| How is history stored and persisted? | [`crates/ion-model/src/page_snapshot.rs`](../crates/ion-model/src/page_snapshot.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs), [`docs/engineering/performance-roadmap.md`](engineering/performance-roadmap.md) |
| How does the domain crate boundary work? | [`crates/ion-model/Cargo.toml`](../crates/ion-model/Cargo.toml), [`src/model.rs`](../src/model.rs), [spec 595](../spec/spec-0595-cargo-workspace-model-crate.md) |
| How is the default desktop profile stored in SQLite? | [`src/app.rs`](../src/app.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs), [spec 594](../spec/spec-0594-sqlite-default-desktop.md), [spec 598](../spec/spec-0598-remove-legacy-desktop-json-migration.md) |
| How does revisioned E2EE/MLS work (legacy vault retired)? | [Section 24](#24-encrypted-desktop-editing-mls-sharing-and-recovery-r19), [`crates/ion-e2ee/src/lib.rs`](../crates/ion-e2ee/src/lib.rs), [spec 0654](../spec/spec-0654-remove-legacy-e2ee-flows.md) |
| How does client server-endpoint failover work and how is Linux + Android redundancy rehearsed? | [Section 26](#26-client-failover-across-redundant-server-nodes), [`src/remote/mod.rs`](../src/remote/mod.rs), [`src/remote/session.rs`](../src/remote/session.rs), [`docs/operations/multi-node.md`](operations/multi-node.md), [`scripts/smoke_android_node.py`](../scripts/smoke_android_node.py) |
| How are physical Android layout/emoji fixes and packaging verified? | [`android/java/com/ionofnotes/app/IonActivity.java`](../android/java/com/ionofnotes/app/IonActivity.java), [`src/android.rs`](../src/android.rs), [`src/ui/palette.rs`](../src/ui/palette.rs), [`docs/operations/android-physical-validation.md`](operations/android-physical-validation.md), [`docs/operations/packaging.md`](operations/packaging.md) |
| How do I build a study programme around this project? | [Section 23](#23-study-programme-and-engineering-practice) |
| How does encrypted desktop editing and MLS sharing work? | [Section 24](#24-encrypted-desktop-editing-mls-sharing-and-recovery-r19), [`crates/ion-e2ee/src/lib.rs`](../crates/ion-e2ee/src/lib.rs), [`src/e2ee/sharing/session.rs`](../src/e2ee/sharing/session.rs), [`src/ui/e2ee/editor.rs`](../src/ui/e2ee/editor.rs) |
| How are workspace crates and the native-first admin portal structured? | [Section 25](#25-workspace-crates-native-first-portal-and-e2ee-benchmark), [`crates/ion-contract`](../crates/ion-contract/Cargo.toml), [`crates/ion-client`](../crates/ion-client/Cargo.toml), [`crates/ion-server`](../crates/ion-server/Cargo.toml), [`docs/adr/adr-032-native-first-clients.md`](adr/adr-032-native-first-clients.md) |
| How is the process documented and reviewed? | [`AGENTS.md`](../AGENTS.md), [`spec/README.md`](../spec/README.md), [`docs/review-response.md`](review-response.md) |

Keep this guide close to the code: when a design changes, update the spec,
the test and the corresponding section here alongside
[`docs/architecture.md`](architecture.md).

## 23. Study programme and engineering practice

This chapter treats the project as a study programme: the goal is to explain
why the main mechanisms exist, reproduce their evidence, diagnose failures and
compare alternatives without leaning on an AI assistant. Use the earlier
chapters for mechanisms and this chapter for learning levels, questions,
experiments and a study plan.

### 23.1 Five levels of learning

Use these levels honestly for each topic. A project can be large while some
topics remain at level 1 or 2; the goal is to move the important ones to
levels 3–5.

| Level | Capability | Evidence |
| --- | --- | --- |
| 1 | Recognise (Reconhecer) | Identify the concept in the code and name the file/flow |
| 2 | Explain (Explicar) | Explain why it was used, its inputs/outputs and trade-offs |
| 3 | Apply (Aplicar) | Implement a similar solution from scratch in a small exercise |
| 4 | Diagnose (Diagnosticar) | Investigate a failure without relying on AI, form a hypothesis and verify it with tests/logs |
| 5 | Design (Projetar) | Compare alternatives, choose one and justify the trade-off and failure modes |

Levels 3–5 are the working target. Being able to say "I used `Arc<Mutex<_>>`"
is level 1. Explaining why the lock is held for only one mutation and why the
persistence worker is outside it, then writing a contention test, is level 4.
Choosing between a lease, a fencing check and a database unique constraint with
explicit failure modes is level 5.

Use AI as reviewer and pair, not as a substitute for understanding: write an
exercise yourself first, then ask the assistant to critique it and write
regression tests.

### 23.2 Self-assessment: eighteen study questions

Mark each question as "can explain without consulting the AI, using examples
from this repository". A blank checkbox is a study queue item, not a verdict.

- [ ] Why Ports and Adapters?
- [ ] Why a modular monolith instead of microservices?
- [ ] How does an edit in the UI reach the database?
- [ ] When to use `Arc`, `Mutex` and `RwLock`?
- [ ] How do ownership and borrowing influence the architecture?
- [ ] Why must network operations not block the UI thread?
- [ ] What problem does a CRDT solve?
- [ ] Why does Ion use Yrs and also an event log?
- [ ] What happens if two nodes try to persist the same workspace?
- [ ] What is the difference between a lease and a fencing token?
- [ ] How do you avoid split-brain?
- [ ] Why offer both SQLite and PostgreSQL?
- [ ] How do you guarantee atomicity in an operation?
- [ ] Why can copying an open SQLite file be insufficient?
- [ ] What is the difference between p50, p95 and p99?
- [ ] How would you identify lock contention?
- [ ] Why use Argon2id instead of SHA-256 for passwords?
- [ ] How do you protect webhooks against SSRF?

The checklist is a personal curriculum. It is not necessary to know every
module; it is necessary to reason correctly about the flows you claim to know.

### 23.3 Answers with project evidence

#### 1. Why Ports and Adapters?

Because the same application must run in-process (desktop local), over HTTP
and WebSocket (self-hosted remote), in tests without a window or listener, and
against multiple persistence adapters. The domain lives in `ion-model` and
knows nothing about egui, SQLite, sockets or HTTP. `Client<A: WorkspaceApi>`
depends on small transport traits; `WorkspaceServer` implements the contract
once for direct and HTTP calls; `WorkspaceStore`, `CollabStore`,
`SnapshotStore`, `AuthStore`, `RateLimitStore` and `WebhookSender` are ports.
The composition root (`src/app.rs`) is the only place that chooses concrete
adapters. `tests/architecture.rs` enforces the direction so the compiler and
tests keep the boundary honest.

#### 2. Why a modular monolith instead of microservices?

Ion has one bounded context: a workspace. A modular monolith gives one
transaction for workspace + collaboration + history, one deployment for a
homelab, and no network failure modes between modules that do not need them.
The modules are split by responsibility (`src/server/`, `src/store/`,
`src/ui/transition/`, `crates/ion-model/`) and architecture tests enforce
dependencies. Microservices would multiply operational complexity (service
discovery, distributed transactions, tracing) before there are independent
scaling or team-ownership needs. The staged Cargo workspace extraction of
`ion-model` shows the growth path: extract a module only when a real boundary
or independent versioning justifies it.

#### 3. How does an edit in the UI reach the database?

A frame renders widgets and collects `Command`s. `apply_commands` routes the
command to its family handler, which calls `Client<A>`. The client encodes a
typed request and invokes `WorkspaceApi` (local `WorkspaceServer` or
`RemoteApi`). The server validates, authorizes, mutates the workspace or a
clustered candidate, records a change/CRDT update, and commits through
`commit_write`/`SnapshotStore` or the ordered persistence worker. Durability is
reported separately: queue admission, worker acknowledgment and catalog
publication are distinct states; `DesktopCatalog` publishes only after the
durable revision is confirmed. The trace is covered in sections 3, 4 and 5.

#### 4. When to use `Arc`, `Mutex` and `RwLock`?

`Arc` shares immutable ownership across threads and snapshots. `Page` and
`Block` wrap `Arc` payloads so cloning is cheap and edits use `Arc::make_mut`
to copy only shared payloads. `Mutex` gives exclusive mutable access to shared
state (the server state, the SQLite connection, session/rate-limit caches);
hold it for short critical sections and never across slow network I/O or UI
work. `RwLock` allows concurrent readers when reads dominate (the versioned
HTTP read snapshot). Prefer ownership transfer or channels over shared locks
when a worker can own its job; the persistence worker, workspace-operation
threads and remote worker follow that pattern. Locks order and bounded waits
matter in the cluster adapters, where row locks and timeouts are part of the
correctness contract.

#### 5. How do ownership and borrowing influence the architecture?

Ownership makes data races and dangling references compile-time errors, but it
also shapes module boundaries. Generic `Client<A>` is statically dispatched and
has no hidden global state; ports are traits, and concrete adapters are
injected. Copy-on-write values (`Arc::make_mut`) avoid cloning large snapshots
during undo, history and speculative writes. Long-lived UI state is explicitly
owned by `IonOfNotesApp`, while worker threads receive owned handles and return
them through channels; the compiler helps enforce that a workspace operation
temporarily takes exclusive client/catalog ownership (`SessionOwnership`).
Borrowing encourages read-only projections (for example `ViewState` and
`ReadView`) instead of passing `&mut Workspace` through rendering code.

#### 6. Why must network operations not block the UI thread?

egui runs an immediate-mode frame loop; a blocking HTTP call or DNS lookup
would freeze rendering, input, accessibility and cancellation. Ion therefore
polls result channels once per frame. `remote_worker` runs blocking `ureq`
REST/CRDT calls on a bounded queue; the WebSocket client runs its own Tokio
runtime; imports parse files off-thread; persistence commits on a background
worker; account jobs return through slots. When a queue is full, work is
queued or deferred (for example pending CRDT updates) instead of blocking the
frame. The tests in `tests/ui.rs` pause storage and assert frames remain
responsive, and the transition coordinator shows waiting/recovery UI while
work finishes.

#### 7. What problem does a CRDT solve?

A CRDT (Conflict-free Replicated Data Type) lets replicas apply concurrent
updates in any order and still converge without a lock per keystroke. Yrs
implements Yjs data structures in Rust. In Ion a page document contains
Y.Text for title/block text (character insertions merge) and Y.Map registers
for block structure, page properties and database rows (per-key conflict
resolution plus explicit row tombstones). A state vector tells which operations
a replica already has; a missing diff is applied idempotently. CRDTs solve
convergence of edits, not authorization, durable ordering, backup or business
invariants — which is why the rest of the system still exists.

#### 8. Why use Yrs and also an event log?

They solve different problems. Yrs merges document state; the change log
(`CollabState.changes`, sequence numbers, WebSocket `?since=`, cluster event
log) orders and delivers changes, supports reconnect/resume, invalidation and
cluster publication. A Yrs **state vector** is not a sequence cursor: one says
which CRDT operations a document has, the other says which committed changes a
client has seen. `tests/realtime.rs` and `tests/crdt.rs` separate the two
notions. Checkpoints and generations add a third lifecycle concern: old
generations are retired and stale clients receive a reset plus rebase.

#### 9. What happens if two nodes try to persist the same workspace?

The PostgreSQL multi-node path allows only the holder of the active workspace
lease to commit. Every write validates the lease token, expected workspace
revision and expected collaboration revision inside the transaction with row
locks; a stale owner, expired lease or same-lease concurrent writer is rejected
and must reload/retry. A rejected mutation is built on a cloned candidate and
never installed in memory, and failed/uncertain persistence triggers mandatory
recovery. SQLite is the single-node/single-writer adapter: its immediate
transaction and WAL make transactions atomic at the file level. The
deterministic tests are in `tests/multi_node_postgres/` and `tests/cluster.rs`.

#### 10. What is the difference between a lease and a fencing token?

A lease is a time-bounded claim: "node A owns workspace W until T". A lease can
expire while a paused process still thinks it owns the resource. A fencing
token (or ownership generation/token plus expected revisions) is checked by
the resource at commit time so any write carrying an old token is rejected even
if the old process wakes up after T. In Ion: workspace leases carry a token and
expected revisions; worker leases carry generation plus `renewal_revision`;
the database validates them inside the committing transaction. Time is read
from the authoritative database clock after lock waits and post-commit
validation stays inside the caller deadline. See section 16 and
`src/cluster/postgres/ownership.rs`.

#### 11. How do you avoid split-brain?

Split-brain means two components both believe they are the single writer and
produce conflicting durable state. Ion avoids multi-master writes: a workspace
has one lease owner at a time in shared PostgreSQL, and every mutation is
fenced and revision-checked by the database. Network partitions cause stale
nodes to lose ownership or fail closed rather than continue writing. The event
log is the shared ordering channel and projections are reloaded coherently when
revisions or markers change. This is not a Raft/Paxos quorum system: the
database is the single source of truth and availability depends on it. Be
explicit about that trade-off when explaining the design; "avoid split-brain"
does not mean "we implemented consensus".

#### 12. Why offer SQLite and PostgreSQL?

SQLite is embedded, zero-ops and fast for local/single-node self-hosting; it
runs inside the same binary and needs only a file/volume. PostgreSQL is for
multi-node deployments and heavier concurrent workloads, providing row locks,
repeatable-read snapshots, advisory locks and COPY staging. Both implement the
same ports, so server use cases do not change. SQLite is now the default
desktop profile as well; fresh profiles are seeded directly without legacy JSON
migration. The adapters
are not identical internally: PostgreSQL supports shared coordination/fencing,
while SQLite provides transaction-local content markers and deltas.

#### 13. How do you guarantee atomicity in an operation?

Choose the adapter boundary around the whole operation. `SnapshotStore` writes
workspace and collaboration state in one SQLite transaction (and updates the
ordered page/block rows, history and catalog metadata as needed); failures roll
back and the server reloads durable state. PostgreSQL uses transactions with
row locks, expected revisions, fencing and optional COPY staging inside the
same transaction. JSON files use temp-file + rename per document, so a single
document is atomic but two documents are not; that is why JSON is limited to
local single-process use and why the complete workspace bundle includes both
SQLite and uploads. Read `src/store/sqlite.rs::persist_snapshots` and
`src/server/persistence/mod.rs` with the failure tests in `tests/persistence.rs`.

#### 14. Why can copying an open SQLite file be insufficient?

A live SQLite database in WAL mode may have committed pages in the `-wal`
file, not yet checkpointed into the main `.db` file; copying only the main file
(or copying while a writer commits) can miss transactions or produce an
inconsistent file. Use SQLite's online backup API or quiesce/checkpoint
correctly, verify the backup's integrity, and include uploaded media in a
separate complete workspace bundle. Ion's `--backup`/`--backup-workspace` and
restore verification (`tests/release.rs`, `scripts/smoke_backup_restore.py`)
exercise this; a database copy alone still excludes uploaded files.

#### 15. What is the difference between p50, p95 and p99?

They are latency percentiles: p50 is the median, p95 means 95% of requests are
at or below that latency, and p99 looks at the slowest 1%. Tail percentiles
expose queueing, lock waits, GC/allocator spikes and cold loads that averages
hide. Ion's benchmark tooling reports nearest-rank percentiles and requires a
meaningful sample count (at least 20 in the clustered matrix); historical runs
on the same host are compared, not cross-host numbers. In `tests/bench_report.rs`
and `src/benchmark.rs`, read how environment compatibility, fixture
cardinality and allocation bytes are checked separately from latency.

#### 16. How would you identify lock contention?

Measure request time, mutex wait and lock hold separately, then correlate tails
with waiting threads and database row-lock waits. Instrument spans and metrics;
run a gated test that holds a lock/gate while another operation attempts to
enter; inspect `pg_stat_activity`/`wait_event_type = 'Lock'` for blocked SQL;
and use the opt-in `worker_lock`/write-coordination benchmarks. In this repo,
worker lease claim/renew/release moved outside the shared server mutex, the
`worker_lock` benchmark measured waiter blocking, and bounded cleanup deadlines
prevent a cleanup lock wait from masking the primary error. Compare the normal
p50/p95 against contended runs rather than assuming a lock is "fast enough".

#### 17. Why use Argon2id instead of SHA-256 for passwords?

SHA-256 is a fast general-purpose hash; an attacker with a password database
can test billions of guesses per second on GPUs/ASICs. Password storage needs a
slow, salted, memory-hard key-derivation function. Argon2id resists parallel
GPU cracking and side-channel trade-offs, and each password gets a random salt
(encoded in the PHC string). Ion uses Argon2id for passwords, while opaque
high-entropy session/API tokens are random values whose SHA-256 hash is stored
so a leaked database does not expose the raw tokens. Fast hashing is
appropriate for high-entropy random tokens, not for low-entropy user passwords.

#### 18. How do you protect webhooks against SSRF?

Treat the destination URL as untrusted input. Require HTTPS (with an explicit
development override only when configured), reject credentials in URLs, reject
private/loopback/link-local/multicast and otherwise unsafe address classes,
resolve the hostname and validate every resolved address before connecting
(DNS rebinding protection), forbid redirects in the HTTP client, use timeouts
and response-size limits, and optionally apply an allowlist. Ion's webhook
validation, sender and tests are in `src/webhooks.rs`,
`src/server/webhook_sender.rs` and `tests/webhook_allowlist.rs`; the webhook
guidance in `docs/security/security-hardening.md` explains the operator boundary.

### 23.4 A learning laboratory: independent experiments

Small experiments are stronger evidence than re-reading a large codebase. Do
each without AI first, then ask an AI to review and test it.

| Experiment | Knowledge demonstrated | Suggested starting point |
| --- | --- | --- |
| Implement a CRDT counter | Convergence and replication | Implement increment-only G-counter and PN-counter with per-replica counters; merge by max per replica; compare with Yrs `Y.Map`/`Y.Text` in `tests/crdt.rs` |
| Build a WebSocket server in Rust | Async communication | Axum/Tokio echo + broadcast room with reconnect/cursor, inspired by `src/server/web/websocket.rs` and `tests/realtime.rs` |
| Two threads modifying state | Concurrency and synchronization | Compare `Arc<Mutex<_>>`, channels and `RwLock`; write a test where a lock is held across a delay and explain why that is a bug |
| Persistent event queue | Durability and recovery | Write events + ack state in one SQLite transaction; restart and resume from an idempotency key; compare `cluster_publications` and `tests/cluster.rs` |
| Expired lease between processes | Distributed coordination | Two local processes claim a lease row; expire/pause the first on a row lock; prove its late write is rejected by a fencing token, not only by time |
| Simple egui editor | Immediate-mode GUI | Text buffer + focus ID + keyboard events + headless `egui::Context` test; compare `src/ui/app.rs` and `tests/ui.rs` |
| JSON vs SQLite writes | Performance engineering | Persist the same page revisions with full JSON rewrite vs normalized SQLite; measure p50/p95 and allocated bytes separately from disk size |
| Failure during a transaction | Atomicity | Inject an error after the first write in one transaction and verify rollback; compare `tests/persistence.rs` and SQLite `persist_snapshots` |

For every experiment, write down: the invariant, the failure you injected, the
measurement before/after and what you would change at 100x scale.

### 23.5 Writing and teaching topics

A large repository is easier to understand when concrete investigations are
written down. Each topic below can be built from specs, tests and this guide:

| Article | Competence demonstrated | Evidence to link |
| --- | --- | --- |
| How I built a collaborative workspace in Rust | Architecture, ports/adapters, composition root | `docs/adr/adr-002`, `docs/architecture.md`, `tests/architecture.rs` |
| How two users edit the same page simultaneously | CRDTs, state vectors, convergence | `tests/crdt.rs`, `tests/ui_crdt.rs`, `src/server/crdt.rs` |
| What I learned implementing failover and fencing tokens | Distributed systems, leases, clocks, transactions | `src/cluster/postgres/`, `tests/multi_node_postgres/`, sections 16–20 |
| How I reduced write amplification in PostgreSQL | Performance engineering, measurement method | sections 17 and 22, `docs/engineering/performance-roadmap.md`, `tests/postgres_perf.rs` |
| Why I chose egui instead of Electron | Product engineering and trade-offs | V1 constraints, `docs/adr/adr-001`/`adr-002`, `docs/ui-guidelines.md`, `tests/visual_matrix.rs` |
| How I use SDD and TDD with AI agents | Engineering methodology | `spec/`, `tests/`, `docs/contributor-guide.md`, `AGENTS.md`, review ledger |
| What I discovered dogfooding a conlang | Quality, UX, real user feedback | `docs/operations/dogfooding.md`, `docs/operations/android-physical-validation.md`, incident write-ups |

#### Reproducing the large-workspace benchmark case study

A useful engineering case study is not "3,134 ms became 426 ms"; it is
explaining how the number can be trusted and what changed.

The recorded diagnostic comparison in `docs/engineering/performance-roadmap.md` (sections
14/21.2) uses the `large` fixture (1,000 pages, 50,000 blocks), PostgreSQL 16
on Windows, debug profile, baseline `full_workspace_replace`:

- Before (spec 495): **3,134.60 ms**, **280.63 MB** allocated, 5,079 heap blocks.
- After baseline COPY reuse (specs 562/564, recorded with spec 560): **426.93 ms**,
  **11.64 MB** allocated — about **7.3× faster** and **95.9% fewer allocated
  bytes** in that diagnostic run.

Why the improvement happened: old full-scope replacement serialized/staged
every block row; the optimized path passes the last persisted workspace as a
baseline, detects unchanged copy-on-write blocks (`shares_payload`/
`same_stored_payload`), stages `NULL` JSON for them and lets PostgreSQL join
the existing `workspace_blocks` row, preserving stored bytes and updating only
location columns when needed. Truly changed/new blocks still serialize once.
The workload asserts fixture cardinality (1,000 × 50,000, not a mistaken
`pages * blocks_per_page`), exact applied/final stored text, and row-change
counts (for example `1/3/0` inserts/updates/deletes for the replace), so the
comparison is equivalent rather than a fixture accident.

Limits to state when reporting it: the numbers are debug-profile diagnostics
from a recorded Windows host, allocation is not resident memory, snapshot
hydration still allocates roughly 286–292 MB at 50,000 blocks, and the result
does not prove Ion is faster than other applications. To make a defensible
claim: rerun the exact fixture on the same hardware in release mode with
alternating runs, publish the artifacts and environment, and use the
[benchmark protocol](engineering/benchmarking.md). Alternatives considered were scoped page
writes (already flat), server-side row diff, COPY staging, and baseline byte
reuse; the trade-off is that changed blocks still pay one serialization and
full history reconstruction still costs a complete projection when recovery
requires it.

### 23.6 Dogfooding and incident records

The conlang workspace is not just a demo: it is an environment where another
person discovers real failures. When something breaks, write an incident
record instead of only fixing it:

1. How the problem was reproduced (steps, client, server version, data).
2. How the sync/persistence flow was investigated (logs, tests, snapshots).
3. The root cause, stated as an invariant that was violated.
4. Alternatives considered and the trade-off accepted.
5. The regression test that fails before the fix and passes after it.
6. How the fix was verified with the real user/device.
7. What documentation, spec or review-ledger entry changed.

Tie the work back to the repository's SDD/TDD loop: a bug becomes a test and a
spec; a design trade-off becomes an ADR; a benchmark becomes a reproducible
artifact. This is closer to disciplined engineering practice than adding features
without operational evidence. The operational safety rules (single-node,
SQLite, complete backups including uploads, independent Markdown exports,
disposable workspaces for destructive tests) are in
[the dogfooding runbook](operations/dogfooding.md).

### 23.7 Twelve-week study plan

Use this as a discipline of reading code, hands-on experiments and oral
explanation. The plan covers the foundational topics and goes deeper into
concurrency, distributed systems and production concerns.

| Weeks | Focus | Practical output | Read first |
| --- | --- | --- | --- |
| 1–2 | Rust ownership, borrowing, traits, errors | Scratch copy-on-write page/block type, generic client, custom error enum and tests | `crates/ion-model/src/page.rs`, `block.rs`, `src/client/mod.rs`, `src/auth.rs` |
| 3–4 | Hexagonal architecture, client/server flow and UI boundaries | Trace one edit end-to-end on paper; add an in-memory store adapter in a scratch branch and explain which layers changed; build a custom egui widget with keyboard focus, accessibility and a headless test | `src/app.rs`, `src/server.rs`, `src/store.rs`, `src/ui/app.rs`, `src/ui/widgets/`, `tests/visual_matrix.rs` |
| 5–6 | Tokio, WebSocket and concurrency | Echo/broadcast WebSocket server with reconnect and cursor; measure a blocked lock vs a channel handoff; prove a paused persistence worker keeps a frame responsive | `src/server/web/websocket.rs`, `src/server/web/mod.rs`, `src/server/persistence/mod.rs`, `src/remote/realtime.rs`, `src/ui/remote_worker.rs`, `tests/persistence.rs` |
| 7–8 | CRDTs, Yrs, anchors and eventual consistency | Counter or text convergence exercise; trace state vector vs event cursor vs checkpoint generation; extend text/anchor tests with Unicode combining marks or emoji | `src/server/crdt.rs`, `src/ui/crdt.rs`, `crates/ion-model/src/text_edit.rs`, `tests/crdt.rs`, `tests/ui_crdt.rs`, `tests/comments.rs`, `spec/spec-042-*`, `spec/spec-563-*` |
| 9–10 | PostgreSQL, transactions, locks and coordination | Two-process lease/fencing experiment; inspect row locks and bounded cleanup; run opt-in cluster tests if Docker/PostgreSQL is available | `src/store/postgres/`, `src/cluster/postgres/`, `tests/multi_node_postgres/`, sections 16–21 |
| 11–12 | Performance, observability, security and release engineering | Reproduce a benchmark scenario and write a protocol-compliant report; audit a webhook URL against SSRF; exercise Argon2id and E2EE vault errors; write a one-resource API compatibility matrix and trace a release workflow job | `docs/engineering/benchmarking.md`, `docs/engineering/performance-roadmap.md`, `docs/security/security-hardening.md`, `src/webhooks.rs`, `crates/ion-e2ee/src/crypto.rs`, `docs/api-contract.md`, `.github/workflows/release.yml`, `docs/operations/deployment.md` |

For every week, finish with a 10-minute explanation without consulting the AI
and one small test or artifact you wrote yourself.

### 23.8 How to use this guide while studying

For each feature or review round, write six answers before opening the AI:

1. What problem does it solve?
2. Why was this design chosen?
3. What alternatives existed and why were they rejected?
4. What are the limits and failure modes?
5. How is it tested and proven?
6. Which invariant breaks first if I change it carelessly?

Then use the AI to challenge your answers, look for counterexamples and propose
regression tests. This keeps the tool in the reviewer/accelerator role while the
understanding, decisions and diagnosis remain yours. Be explicit about which
parts were produced with an assistant and make sure you can explain, test and
change every part you rely on.

### 23.9 Recent architecture additions and where to read them

- **Default desktop SQLite:** `src/app.rs`,
  `src/app/desktop_session.rs`, `src/store/sqlite.rs` schema v6,
  `tests/app.rs`, `tests/sqlite_store.rs`,
  `spec/spec-0594-sqlite-default-desktop.md`; fresh profiles seed directly
  (legacy desktop JSON import was removed by `spec/spec-0598-remove-legacy-desktop-json-migration.md`).
- **Independent domain crate:** `crates/ion-model/Cargo.toml`,
  `crates/ion-model/src/`, `src/model.rs` facade, `tests/architecture.rs`,
  `spec/spec-0595-cargo-workspace-model-crate.md`.
- **End-to-end encrypted vault (legacy format, retired by spec 0654) and current E2EE/MLS domain:** `crates/ion-e2ee/src/{lib,crypto,e2ee,sharing}.rs`,
  `src/e2ee/sharing/`, `src/ui/e2ee/editor/`, `tests/e2ee_sharing.rs`,
  `tests/remote.rs` (encrypted editor headless tests), `spec/spec-0654-*`
  through `spec/spec-0670-*`; E2EE now uses revisioned encrypted snapshots and
  per-page MLS groups with the production disclaimer.
- **Workspace crates and facade boundaries:** `crates/ion-contract`,
  `crates/ion-e2ee`, `crates/ion-client`, `crates/ion-server`,
  `crates/ion-model`, `src/model.rs`, `src/client/mod.rs`,
  `tests/architecture.rs` (specs 0655–0659).
- **Native-first web retirement and admin portal:** `docs/adr/adr-032-native-first-clients.md`,
  `src/server/web/assets/portal.*`, `src/server/web/web_app.rs`,
  `tests/web.rs`, specs 0664–0669.
- **E2EE production disclaimer:** `README.md`, `docs/security/e2ee.md`,
  DISCLAIMER.md and spec 0670; E2EE is supported for production by project
  decision with no absolute guarantee and independent audit outstanding.
- **E2EE benchmark:** `tests/e2ee_perf.rs` and
  `docs/engineering/performance-roadmap.md` (spec 0662).
- **Typed databases, formulas, rollups, OpenAPI, tokens and SDKs:** specs
  574–593 and the corresponding sections in `docs/architecture.md`,
  `docs/api-contract.md`, `docs/security/security-hardening.md` and `sdk/README.md`.


## 24. Encrypted desktop editing, MLS sharing and recovery (R19)

### 24.1 Two workspace modes and revisioned snapshots

**Problem.** A conventional workspace uses plaintext pages, server search and
CRDT. E2EE must keep content opaque to the server while still supporting local
editing, revisions, sharing, revocation and recovery.

**Mechanism.** A workspace has exactly two explicit modes: `conventional` and
`e2ee`. In E2EE mode the server stores opaque encrypted page records
(`EncryptedE2eePage { page_id, revision, blob, updated_at, updated_by }`) and
public metadata only. Private pages use a per-page key derived from the
workspace content key; shared pages use the exporter key of a per-page OpenMLS
group. Both go through one server snapshot writer
(`src/server/handlers/encrypted_pages.rs`) that validates structure and expected
revision, increments the revision and records actor/time metadata. The legacy
vault, encrypted attachment API and encrypted sync-log format were retired by
spec 0654.

**Where to read.** [`crates/ion-e2ee/src/lib.rs`](../crates/ion-e2ee/src/lib.rs),
[`src/server/handlers/encrypted_pages.rs`](../src/server/handlers/encrypted_pages.rs),
[`src/server/handlers/shared.rs`](../src/server/handlers/shared.rs),
[`tests/e2ee_workspace.rs`](../tests/e2ee_workspace.rs),
[`tests/e2ee_security.rs`](../tests/e2ee_security.rs), specs 0606 and 0653–0654.

**Limits.** The server can see page ids, revisions, member/device identity and
traffic metadata. Encrypted real-time co-editing and MLS-integrated
attachments are still pending; content is revisioned snapshots. A server backup
alone cannot reconstruct shared MLS pages without a remaining authorized
device.

**Exercises.** Explain why expected revisions must be checked before writing an
encrypted page record. Trace `encrypt_page_content` vs `MlsDevice::seal_group_page`
and list what each AAD binds.

### 24.2 Device identity, HPKE envelopes and OpenMLS groups

**Problem.** Devices need durable signing and key-exchange identities; devices
and groups need verifiable membership and epochs; a compromised or lost device
must not keep reading new snapshots.

**Mechanism.** Each device has an Ed25519 OpenMLS credential and X25519 HPKE key
pair, serialized privately only in the credential store. Enrollment is
self-signed; later devices require approval by an active trusted device and
code-confirmed verification. A private workspace content key is sealed to each
trusted device with HPKE (`key_envelope`), while the recovery key decrypts the
owner-managed recovery envelope. Shared pages have per-page OpenMLS groups
whose KeyPackages, commits and Welcomes are delivered as signed `MlsRequest`s.
MLS changes (`Advance`) carry grants, delivery changes and a new sealed page
blob in one atomic server mutation. `MlsAction::Save` records bounded
per-page receipts so a repeated signed request returns its confirmation
instead of a false conflict.

**Where to read.** [`crates/ion-e2ee/src/e2ee.rs`](../crates/ion-e2ee/src/e2ee.rs)
(now in `crates/ion-e2ee`), [`crates/ion-e2ee/src/e2ee/checkpoint.rs`](../crates/ion-e2ee/src/e2ee/checkpoint.rs),
[`crates/ion-e2ee/src/sharing.rs`](../crates/ion-e2ee/src/sharing.rs),
[`src/server/handlers/mls.rs`](../src/server/handlers/mls.rs),
[`src/e2ee/sharing/session.rs`](../src/e2ee/sharing/session.rs),
[`tests/e2ee_identity.rs`](../tests/e2ee_identity.rs),
[`tests/e2ee_sharing.rs`](../tests/e2ee_sharing.rs), specs 0604–0605,
0639–0643, 0647, 0650–0652, 0661.

**Limits.** The current desktop UI edits titles/text snapshots, not arbitrary
structured rich content; MLS-only recipients do not receive the workspace
content key, so private pages unavailable without a key remain separate.
History retention is bounded (64 transitions); a device behind the floor must be
explicitly readmitted with a fresh KeyPackage/Welcome.

**Exercises.** Trace a Welcome from owner add-commit to recipient
`join_page_group`; explain why a removed device keeps a `Removed` checkpoint. Why
does reusing the same `MlsRequest` id/signature return a saved confirmation
while a different stale revision returns HTTP 409?

### 24.3 Delivery replay, isolation and bounded history

**Problem.** A flaky network or one bad page must not corrupt device state or
break the whole catalog; an infinitely growing commit log would make every
refresh expensive.

**Mechanism.** `synchronize` validates the shared page/locally ordered
transitions, chooses the latest Welcome at or after the local epoch, processes
commits sequentially and verifies enrolled leaf signing keys. `SharingSession::refresh`
wraps each page in a sealed checkpoint; a failure restores the checkpoint and
records a per-page `SharedPageIssue` (`RecoveryRequired`, `AwaitingEnrollment`,
`Unavailable`, ...), while valid pages still progress and persist. Server
groups retain at most 64 transitions and raise `history_floor` when older
commits are pruned; consumed KeyPackage references live in a persisted set so
replays are rejected after pruning. `SharingSession::recover_device` atomically
removes a stale leaf and adds a fresh package in one Advance; the stale device
joins the new Welcome and catches up.

**Where to read.** [`src/e2ee/sharing/delivery.rs`](../src/e2ee/sharing/delivery.rs),
[`src/e2ee/sharing/session.rs`](../src/e2ee/sharing/session.rs),
[`crates/ion-e2ee/src/sharing.rs`](../crates/ion-e2ee/src/sharing.rs),
[`src/collab.rs`](../src/collab.rs) (`consumed_mls_packages`),
[`tests/e2ee_sharing.rs`](../tests/e2ee_sharing.rs):
`mls_refresh_isolates_invalid_pages_and_persists_valid_progress`,
`mls_history_retention_marks_stale_device_for_recovery_and_readmits_it`.

**Limits.** A modified local page that fails after partial in-memory mutation
is rolled back from its sealed checkpoint; if the checkpoint itself cannot be
opened the refresh fails closed. Readmission requires a full-access group
device and a fresh KeyPackage from the stale device.

**Exercises.** Why must the failed page restore its checkpoint before other
pages' changes are persisted? Compute `history_floor` after retaining the last
64 of 80 rotations.

### 24.4 Desktop editor concurrency, conflicts and incremental sync

**Problem.** Editing while a refresh/save request is in flight can overwrite
newer text, hide revision conflicts, or publish an unconfirmed draft.

**Mechanism.** `Entry` stores two snapshots: active `page` draft and last
confirmed `remote` snapshot; `edit_generation` increments on every edit. On
refresh completion drafts are merged rather than replaced; if both local and
remote changed, a `Conflict` is recorded while the draft stays visible. The
editor offers **Compare versions**, **Save draft as new page** and confirmed
**Reload remote version**. Sharing requires the page to be clean and
conflict-free and shows the confirmed revision; permission changes clone the
confirmed `remote` snapshot, never the draft. Scheduled refresh calls
`GET /api/v2/e2ee/catalog?since=cursor`: the server keeps a bounded encrypted
catalog change log; no changes require no page listing/decryption, private
changes download only changed ciphertext, and directory/MLS changes or evicted
cursors trigger a full recovery refresh. Save acknowledgments participate in
close transitions.

**Where to read.** [`src/ui/e2ee/editor.rs`](../src/ui/e2ee/editor.rs),
[`src/ui/e2ee/editor/view.rs`](../src/ui/e2ee/editor/view.rs),
[`src/e2ee/catalog.rs`](../src/e2ee/catalog.rs),
[`src/server/handlers/shared.rs`](../src/server/handlers/shared.rs),
[`tests/remote.rs`](../tests/remote.rs): `encrypted_editor_refresh_preserves_typing_during_manual_refresh`,
`encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`,
`encrypted_sharing_requires_a_saved_confirmed_revision`,
`encrypted_editor_scheduled_refresh_uses_incremental_catalog`.

**Limits.** Conflict resolution is draft-preserving rather than automatic
semantic merge; stored complex rich-text blocks are retained as-is. Full
refresh remains the fallback for recovery and directory changes.

**Exercises.** Trace a refresh started at generation 4 while the user types at
generation 5; what fields change on completion? Why is a cursor delta safe only
when no draft is pending or the merge preserves the draft?

### 24.5 Revocation impact, recovery policy and production disclaimer

**Problem.** Revoking a device can remove the only full-access administrator;
server backup alone does not recover MLS-shared pages; users need clear
emergency and recovery paths.

**Mechanism.** `GET /api/v2/e2ee/devices/{id}/revocation-impact` reports
affected pages, auto-updatable pages and pages that would lose the only
administering device. The UI shows this before confirmation but never blocks
emergency revocation. The recovery matrix in `docs/security/e2ee.md` defines
server loss, one device, last administrator, all devices lost, old backups,
long-offline devices and compromised revocation. Explicitly recovered devices
replace stale group state through a fresh Welcome; removed devices can rejoin
the same device identity; drafts survive conflicts.

Under spec 0670 E2EE is supported for production by project decision **with the
README production disclaimer**: no independent third-party cryptographic audit
has been completed and no absolute security guarantee is made. Operators must
protect recovery keys and trusted devices, keep tested offline backups and
validate the threat model.

**Where to read.** [`docs/security/e2ee.md`](security/e2ee.md),
[`docs/operations/client-distribution.md`](operations/client-distribution.md),
[`src/server/handlers/devices.rs`](../src/server/handlers/devices.rs),
[`tests/e2ee_sharing.rs`](../tests/e2ee_sharing.rs),
[`spec/spec-0670-e2ee-production-disclaimer.md`](../spec/spec-0670-e2ee-production-disclaimer.md).

**Limits.** If no authorized device retains an MLS group checkpoint and the
group's administrator is gone, shared pages are declared unrecoverable rather
than silently replacing security with a server-side backdoor.

**Exercises.** Reproduce the `LosingLastAdministrator` impact with two devices
and one page; explain why emergency revocation stays enabled and what the
operator must do first.

## 25. Workspace crates, native-first portal and E2EE benchmark

### 25.1 Compiler-enforced crate boundaries

**Problem.** A growing root crate mixes request/response contracts, crypto,
client, route policy and server state; text-only architecture rules are easy to
bypass.

**Mechanism.** The Cargo workspace now has five crates, each guarded in
`tests/architecture.rs`:

| Crate | Responsibility | Key dependency rule |
| --- | --- | --- |
| `ion-model` | domain entities, properties, formulas, snapshots, `Access`/`PageVersion` | no UI, server, client, store, crypto or async runtime deps |
| `ion-e2ee` | device identity, HPKE, encrypted content, MLS, checkpoints, sharing protocol | depends on `ion-model` + crypto crates only; no UI/server/store/client |
| `ion-contract` | `Method`, `ApiRequest/Response`, `Envelope`, `ApiError`, capabilities, version constants, URL encoding | shared, no root/server/UI deps |
| `ion-client` | typed core `Client<A>`, retry and request-based resource modules | depends on contract/model/e2ee only; no root crate |
| `ion-server` | declarative route policy, capabilities, OpenAPI generation | depends on contract/serde_json only; full state extraction evaluates later |

`src/model.rs` re-exports `ion-model` + `ion-e2ee`; root `src/client/mod.rs`
wraps `ion_client::Client` with `Deref`/`DerefMut` and keeps domain extensions;
root server route files are facades over `ion-server`. Persistence ports live
together in `src/store/ports.rs`; ADR-031 defers `ion-storage` until
collaboration/cluster DTOs have their own boundary.

**Where to read.** [`tests/architecture.rs`](../tests/architecture.rs),
[`crates/ion-contract/src/lib.rs`](../crates/ion-contract/src/lib.rs),
[`crates/ion-e2ee/src/lib.rs`](../crates/ion-e2ee/src/lib.rs),
[`crates/ion-client/src/lib.rs`](../crates/ion-client/src/lib.rs),
[`crates/ion-server/src/lib.rs`](../crates/ion-server/src/lib.rs),
[`docs/adr/adr-031-storage-ports-evaluation.md`](adr/adr-031-storage-ports-evaluation.md),
specs 0655–0659.

**Limits.** `ion-server` currently contains application contracts/policy rather
than the complete server state/use-cases; full server storage extraction remains
deferred by ADR-031 criteria.

**Exercises.** Add a new contract type once in `ion-contract` and use it from
server + client without a root dependency. Explain why `ion-client` cannot
depend on the root crate without a cycle.

### 25.2 Native-first clients, administrative portal and legacy retirement

**Problem.** Serving an editing web client from the same server that stores
E2EE ciphertext duplicates editing work and weakens the trust boundary; legacy
vault/attachments/sync flows add unsupported compatibility surface.

**Mechanism.** ADR-032 makes native desktop/Android clients the only editing
and E2EE clients. The server serves a minimal same-origin administrative portal
(`/`, `/account`, `/admin`, `/download`, `/auth/verify-email`,
`/auth/reset-password`, `/invite`; `/app` redirects to `/admin`) with account,
invite, password/reset and session operations, server status and read-only
device metadata. It exposes no page/block/search/media/CRDT/WebSocket/MLS/
recovery/private-key/decryption/push operations and uses DOM APIs without
`innerHTML`. PWA manifest, service worker, browser push API and editor assets
were removed (specs 0667–0668). The legacy vault/attachment/sync API was
removed (spec 0654). Client distribution policy is in
`docs/operations/client-distribution.md`.

**Where to read.** [`docs/adr/adr-032-native-first-clients.md`](adr/adr-032-native-first-clients.md),
[`src/server/web/assets/portal.html`](../src/server/web/assets/portal.html),
[`src/server/web/assets/portal.js`](../src/server/web/assets/portal.js),
[`src/server/web/web_app.rs`](../src/server/web/web_app.rs),
[`tests/web.rs`](../tests/web.rs),
[`docs/operations/client-distribution.md`](operations/client-distribution.md),
specs 0654, 0664–0669.

**Limits.** The browser has no document editing/offline experience; users must
install a native client. E2EE keys and device approval never enter the
browser.

**Exercises.** Add a portal link only after checking it does not call a
forbidden content/key API; run the forbidden-capability web test. Why is a
server-delivered JS client weaker for E2EE than an installed native binary?

### 25.3 E2EE performance harness and production operational discipline

**Problem.** E2EE performance depends on catalog size, device count and MLS
history size; unbounded polling would multiply traffic.

**Mechanism.** `tests/e2ee_perf.rs` is opt-in (`ION_OF_NOTES_PERF=1`) and
measures 500 encrypted pages (encrypt/decrypt and incremental 10-page decrypt),
64 enrolled/validated devices and 80→64 transition compaction/serialization.
Recorded debug numbers are in `docs/engineering/performance-roadmap.md` section
"E2EE catalog, device and history benchmark" (spec 0662). Incremental catalog
polling (spec 0660) avoids full page listing/decryption when no changes exist;
history retention (spec 0661) bounds response/memory cost. Operators should
monitor traffic and keep offline backups/recovery drills aligned with the
production disclaimer.

**Where to read.** [`tests/e2ee_perf.rs`](../tests/e2ee_perf.rs),
[`docs/engineering/performance-roadmap.md`](engineering/performance-roadmap.md),
[`README.md`](../README.md) (E2EE production disclaimer).

**Limits.** The E2EE benchmark is debug-profile diagnostic evidence, not a
release SLA; ML-KEM/large structured encrypted documents are outside current
measurements.

**Exercises.** Reproduce the opt-in benchmark and compare incremental 10-page
decrypt against full 500-page decrypt. Propose a cursor/retention change and
identify which tests would fail if stale devices were silently dropped.


## 26. Client failover across redundant server nodes

**Problem.** A self-hosted deployment can run more than one server node behind
separate addresses or behind a load balancer. If the active address stops
answering, the client should continue on another node without losing the
workspace session or the event cursor.

**Mechanism.** `parse_server_endpoints` validates and deduplicates a
comma/semicolon/newline-separated list. `RemoteSession` stores optional
`failover_urls` and `last_good_url` without changing the credential key, so old
session files load and restore order is last-good first then configured
priority. `EndpointPool` owns the active index shared by cloned `RemoteRest`
clients, media downloads and the WebSocket reconnect loop. A transport error or
502/503/504 rotates to the next candidate; a 4xx response is returned without
failover. The desktop view shows endpoint guidance, Active node and a
failover-connected status; `sync_active_server_endpoint` reflects runtime
switches after a request.

**Where to read.** [`src/remote/session.rs`](../src/remote/session.rs),
[`src/remote/mod.rs`](../src/remote/mod.rs),
[`src/remote/realtime.rs`](../src/remote/realtime.rs),
[`src/app/desktop_session.rs`](../src/app/desktop_session.rs),
[`src/ui/apply/server.rs`](../src/ui/apply/server.rs),
[`docs/operations/multi-node.md`](operations/multi-node.md),
[`tests/remote.rs`](../tests/remote.rs) (`server_endpoint_lists_preserve_priority_and_validate_each_entry`,
`failover_session_roundtrips_and_tries_last_good_endpoint_first`,
`login_endpoints_fails_over_from_an_unreachable_node`,
`runtime_rest_and_media_transport_fail_over_to_a_live_node`,
`websocket_uses_the_shared_failover_endpoint_pool`).

**Where to read for Linux + Android nodes.** The physical Android server
rehearsal (`scripts/smoke_android_node.py`, wrapped by
`scripts/bash/smoke-android-node.sh` and
`scripts/powershell/smoke-android-node.ps1`) starts PostgreSQL/Redis containers,
a Linux node and a pushed `aarch64-linux-android` server node with `adb reverse`
for PostgreSQL/Redis and `adb forward` for HTTP, using PostgreSQL content
storage so no shared filesystem is needed. It verifies cross-node auth/pages/
CRDT/media and stops/restarts each node to prove the survivor keeps serving and
the restarted node catches up (`docs/operations/multi-node.md` section 1.1).

**Limits.** Failover assumes shared PostgreSQL/Redis/content storage; two
standalone SQLite nodes are separate workspaces. Runtime failover retries only
when no response arrives or the node returns 502/503/504; a response already
accepted by another node is not replayed, and HTTP 4xx errors do not switch
nodes. The client sticks to the last-good node to avoid flapping.

**Exercises.** Stop node A while a client is connected and predict the new
`base_url()` and `/ready` sequence. Explain why the credential key stays keyed
by the primary URL even when `last_good_url` is node B.

## 27. Android physical validation and offline CRDT recovery (spec 0679)

**Problem.** Passing a desktop-style headless test does not prove a native
Android tablet behaves correctly: the soft keyboard can cover the focused
block, the Java `NativeActivity` shell must provide an `InputConnection`, and
an offline edit can fail after the local CRDT document has already advanced.
If the retry falls back to a whole-page REST `PATCH`, a concurrent remote edit
can be overwritten; if a successful retry does not resync, the tablet UI can
show stale text while the server already merged both edits.

**Mechanism.** `IonActivity` extends `NativeActivity`, reports
system-bars/cutout/IME insets to Rust, hosts a focusable `IonContentView` with
an `IonInputConnection` forwarding preedit/commit/backspace through JNI, and
exposes the app-specific external files directory for workspace exports. The
UI applies the IME bottom inset to its safe area, widens the focused block clip
for the frame where the keyboard opens, scrolls that block above the keyboard,
and defers keyboard reopen to the next frame so egui-winit does not hide it.
On the sync side, failed text CRDT updates are requeued and retried on the
debounce timer; structural CRDT updates keep an optimistic baseline that is
restored on failure; text-only diffs wait for CRDT retry/recovery instead of
falling back to a page-replacing REST `PATCH`; and a successful retried update
triggers a CRDT sync so the merged server state reaches the UI. On the server,
a REST snapshot reseed applies the minimal character diff between the current
and desired text (`apply_text_snapshot` in `src/server/crdt.rs`, spec 0696)
instead of deleting the whole range and reinserting it. Deleting and
reinserting gives the remote text new CRDT item identities, so a concurrent
offline append anchored after the old text can land before the new prefix
(` TabletServer Overview`); the minimal diff preserves the original character
identities and yields `Server Overview Tablet`.

**Where to read.** [`src/android.rs`](../src/android.rs),
[`android/java/com/ionofnotes/app/IonActivity.java`](../android/java/com/ionofnotes/app/IonActivity.java),
[`src/ui/app.rs`](../src/ui/app.rs),
[`src/ui/render/content/blocks.rs`](../src/ui/render/content/blocks.rs),
[`src/ui/apply/remote.rs`](../src/ui/apply/remote.rs),
[`src/ui/apply.rs`](../src/ui/apply.rs),
[`src/ui/remote_worker.rs`](../src/ui/remote_worker.rs),
[`src/server/crdt.rs`](../src/server/crdt.rs),
[`tests/crdt.rs`](../tests/crdt.rs)
(`rest_snapshot_reseed_preserves_offline_append_order`),
[`tests/remote.rs`](../tests/remote.rs)
(`remote_crdt_update_failure_is_retried_until_saved`,
`remote_structural_crdt_update_failure_is_retried_until_saved`,
`remote_offline_text_edit_merges_with_concurrent_remote_edit`),
[`docs/operations/android-physical-validation.md`](operations/android-physical-validation.md).

**Limits.** TalkBack/accessibility was still a release blocker when spec 0679
ran because the NativeActivity surface exposed only generic Android views and
eframe restricts accesskit to `android-game-activity`; spec 0680 closes that
gap with an independent AccessKit Android delegate (section 28). The
independent third-party cryptographic audit remains external. Gboard hides
itself on rotation while text/cursor survive; a custom IME with a visible
preedit kept the preedit and keyboard through rotation. A 15-second HTTP
timeout means offline retry can take up to timeout plus the 5-second debounce.

**Exercises.** Trace what happens when a tablet text edit fails while another
client edits a different block and the tablet reconnects: which update is
requeued, why no REST `PATCH` is sent, when the server generation reset is
observed, and how the post-retry sync updates the tablet UI? Then open the
Android UI hierarchy with TalkBack enabled and explain how the semantic tree
is built and how a TalkBack click becomes an app command (section 28).

## 28. Android TalkBack accessibility bridge (spec 0680)

**Problem.** eframe 0.37 rejects `accesskit` with `android-native-activity`,
and its `accesskit_winit` Android adapter targets GameActivity, while the app
must keep the NativeActivity shell from specs 0675/0679. Without a bridge,
TalkBack only sees generic `View` nodes: no page title, sidebar links, block
values, save status, button labels or settings rows, and no way to activate
controls.

**Mechanism.** `accesskit_android::InjectingAdapter` installs a
`View.AccessibilityDelegate`/`AccessibilityNodeProvider` on the existing
`IonContentView` (`IonActivity.accessibilityHostView`). The Rust bridge
(`src/android.rs`) lazily attaches from `ndk_context`, queues
`ActionRequest`s, requests repaints, and sends a full `TreeUpdate` each frame
while TalkBack is active. `src/ui/accessibility.rs` builds that tree from app
state: top bar, sidebar links, page title, block editors with their text as
values, to-do checkboxes, save status, settings tabs/rows, and open overlays
(library, share, search, inbox, page actions, version history, shortcuts, new
tab, first-run and onboarding). Actions map to existing `Command`s or direct
block focus/text edits, so TalkBack follows the same use cases as touch.
`Role::Label` nodes mirror their title into `value` because AccessKit's
Android content description for that role comes from value. When a block is
activated, `request_keyboard` is deferred until the next frame where
`egui_wants_keyboard_input()` is true, so the IME opens instead of dropping
the request.

**Where to read.** [`src/ui/accessibility.rs`](../src/ui/accessibility.rs),
[`src/android.rs`](../src/android.rs),
[`android/java/com/ionofnotes/app/IonActivity.java`](../android/java/com/ionofnotes/app/IonActivity.java),
[`src/ui/app.rs`](../src/ui/app.rs),
[`tests/accessibility.rs`](../tests/accessibility.rs),
[`tests/android.rs`](../tests/android.rs),
[`docs/operations/android-physical-validation.md`](operations/android-physical-validation.md)
(spec 0680 record and `talkback-*` evidence under `target/android/physical/`).

**Limits.** The tree is a compact projection of the active app surfaces, not
a full egui accessibility tree; TalkBack text entry uses the existing IME
`InputConnection` path, while `SetValue` dispatch is covered by integration
tests. TalkBack focus traversal was exercised through Android accessibility
actions/instrumentation rather than recorded speech audio. The independent
third-party cryptographic audit remains external.

**Exercises.** Walk through enabling TalkBack on the tablet: how does
`request_initial_tree` trigger the first frame, why does the host node change
from a placeholder to the named root, and why did the keyboard request need
to be checked after `egui_wants_keyboard_input()`? Then trace a TalkBack click
on the `Projects` sidebar link from `ActionRequest` to `SelectPage` and the
resulting tree update.

## 29. R20 stabilization: failover, pending saves, snapshots and packaging (specs 0681–0695)

**Problem.** R20 found failure combinations that single-feature tests missed:
a lost mutation response duplicated page creation on failover; an MLS pending
save could confirm an older draft or block edits after reopen; a catalog cursor
read after a page list could skip a concurrent edit; TalkBack could edit a
locked page; packaging could test a different APK than the distributed
manifest/archive; and the server smoke script missed the v2 version header.

**Mechanism.** v2 mutations carry client-generated UUID `Idempotency-Key`
headers; `WorkspaceServer` records successful responses in memory and in the
existing `cluster_mutations` table for SQLite/PostgreSQL, and `RemoteRest`
only fails over reads or keyed mutations. MLS pending saves store a content
fingerprint and reconcile the previous signed request before saving a newer
draft; refresh reconciles persisted pending saves. The encrypted catalog has
an atomic snapshot endpoint returning pages, shared pages, directory state and
the exact cursor. `Page::editable()` is the single editability rule used by
renderers, commands and the accessibility tree. Packaging stages output in a
sibling directory, reuses `--skip-build` APKs without deleting them, writes
metadata-rich manifests via `scripts/package_manifest.py`, and verifies
directory/checksum/archive identity before replacing the previous package.
MLS refresh uses one baseline checkpoint plus replay on failure; incremental
MLS deltas refresh only changed shared pages; the desktop editor exposes device
recovery actions and the TalkBack tree projects the E2EE editor state.

**Where to read.** [`src/server/routes/v2.rs`](../src/server/routes/v2.rs),
[`src/remote/mod.rs`](../src/remote/mod.rs),
[`src/e2ee/sharing/session.rs`](../src/e2ee/sharing/session.rs),
[`src/e2ee/catalog.rs`](../src/e2ee/catalog.rs),
[`src/ui/accessibility.rs`](../src/ui/accessibility.rs),
[`src/ui/e2ee/editor.rs`](../src/ui/e2ee/editor.rs),
[`scripts/package_manifest.py`](../scripts/package_manifest.py),
[`tests/remote.rs`](../tests/remote.rs), [`tests/e2ee_sharing.rs`](../tests/e2ee_sharing.rs),
[`tests/deployment.rs`](../tests/deployment.rs), [`tests/e2ee_perf.rs`](../tests/e2ee_perf.rs).

**Limits.** The E2EE refresh benchmark is an opt-in single-sample debug
measurement; independent cryptographic audit and external recovery drills
remain outstanding verification items under the spec 0670 production decision.
The `ion-storage` crate remains deferred per ADR-031; `ion-server` now also owns
the mutation identity contract. Physical validation uses a debug APK and a
loopback development server.

**Exercises.** Trace a lost page-create response from `RemoteRest` through the
idempotency key, stored replay response and SQLite reopen. Then trace an MLS
pending save followed by a newer draft, and a failed MLS page after a valid
page using the single baseline checkpoint. Finally run
`python3 scripts/package_manifest.py verify` against a staged package and its
archive and explain why the tested APK hash must match the manifest.

## 30. R30: reconciliation, persistence split and benchmark evidence

**Problem.** R30 found that several independent correctness mechanisms could
still interfere: a rejected reorder partially drained pages, confirmation
reconciliation kept only local changes, a failed desktop snapshot left the
candidate in memory, stale page PATCHes could overwrite a peer edit, duplicate
reused old content, uncertain comment submissions could be evicted and
duplicated, restore dropped subpage markers, and benchmark numbers mixed
synthetic sizing with real paths.

**Mechanism.** Page reorder validates the full permutation before mutation;
confirmations run through `ion_model::ConfirmationController` with three-way
field/block/entity merging and explicit local-draft conflicts; full-page PATCH
carries `edit_revision` and remote confirmation retries only the workspace read;
duplication flushes/defers until its source baseline is confirmed; reversible
page commands carry logical operation slots; unknown comment outcomes and
in-flight submissions stay protected and progress accounting enforces budgets;
restore recomposes missing `ChildPage` markers idempotently; remote comment
results carry typed permanent/retryable errors; editor saves use v2 endpoints;
and persistence coordination is split into admission, worker and recovery
modules with expanded shared conformance and a 4x4 operation/fault matrix.

**Where to read.** [`crates/ion-model/src/diff.rs`](../crates/ion-model/src/diff.rs),
[`crates/ion-model/src/workspace.rs`](../crates/ion-model/src/workspace.rs),
[`crates/ion-client/src/pages.rs`](../crates/ion-client/src/pages.rs),
[`src/client/comments.rs`](../src/client/comments.rs),
[`src/ui/comment_submissions.rs`](../src/ui/comment_submissions.rs),
[`src/server/persistence/admission.rs`](../src/server/persistence/admission.rs),
[`src/server/persistence/worker.rs`](../src/server/persistence/worker.rs),
[`src/server/persistence/recovery.rs`](../src/server/persistence/recovery.rs),
[`tests/common/transactional.rs`](../tests/common/transactional.rs),
[`tests/failure_matrix.rs`](../tests/failure_matrix.rs),
[`tests/release_perf.rs`](../tests/release_perf.rs).

**Limits.** The benchmark numbers are host-local evidence, not cross-host
budgets; external physical Android, Windows-native installation, independent
cryptographic audit and full rolling/recovery rehearsals beyond the executed
Restic and Docker PostgreSQL/Redis checks remain external verification items.
`ion-storage` remains deferred under ADR-031.

**Exercises.** Trace a failed page reorder that is followed by a stale retry,
then explain why the three-way controller keeps the local draft on conflict.
Follow a lost remote comment acknowledgement through the protected submission
slot and typed error classification, then measure a 10,000-page incremental
PATCH with the opt-in release harness and identify which values are asserted
rather than merely printed.


## 31. R31: structural snapshots, edit revisions and incremental confirmation

**Problem.** R31 found that structural snapshot queues could accept dependents
behind a rejected snapshot, page edit tokens were not advanced centrally on
every write path, multi-page structural mutations could persist only partial
diffs, confirmation reconciliation lost remote order, conflicts did not block
autosave, subtree lifecycle and comment submission slots retained stale
intents, and remote save confirmation downloaded the whole workspace.

**Mechanism.** `pending_snapshots` permits one awaiting structural snapshot;
a rejected full snapshot latches failure and blocks queued writes/collab until
baseline recovery. `commit_with_persistence` bumps page `edit_revision` via
`WorkspaceMutationPlan` copy-on-write baseline, covering CRDT, structural,
block/property, import and replacement paths. Structural page mutations use
`write_structural`/full snapshots while clustered scope still resolves page
diffs. Reconciliation merges order three ways; unresolved conflicts gate
`commit_edits` behind shared `ConflictPolicy`/`ConflictResolution`. Subtree
lifecycle confirmations supersede all affected slots; comment submissions
separate attempt-in-flight from durable outcome-unknown, reserve recovery
metadata bytes and classify local pre-request rejections. `/api/v2/workspace/confirmation`
returns compact metadata, order, changed pages and cursor with full-reset
fallback; remote state keeps its confirmation cursor. Restore validates the
restored bundle semantically before publication.

**Where to read.** [`src/server.rs`](../src/server.rs),
[`src/server/persistence/worker.rs`](../src/server/persistence/worker.rs),
[`src/server/persistence/recovery.rs`](../src/server/persistence/recovery.rs),
[`src/ui/apply.rs`](../src/ui/apply.rs),
[`src/ui/transition/readiness.rs`](../src/ui/transition/readiness.rs),
[`src/ui/comment_submissions.rs`](../src/ui/comment_submissions.rs),
[`crates/ion-model/src/diff.rs`](../crates/ion-model/src/diff.rs),
[`crates/ion-model/src/workspace.rs`](../crates/ion-model/src/workspace.rs),
[`src/ops/workspace_bundle.rs`](../src/ops/workspace_bundle.rs),
[`src/client/comments.rs`](../src/client/comments.rs),
[`tests/failure_matrix.rs`](../tests/failure_matrix.rs),
[`tests/release_perf.rs`](../tests/release_perf.rs),
[`tests/load.rs`](../tests/load.rs).

**Limits.** Benchmark and rehearsal numbers are host-local evidence, not
cross-host budgets. Windows native installation, independent cryptographic
audit, further external rolling migration/recovery rehearsals and durable
E2EE draft persistence remain explicit gaps. `ion-storage` remains deferred
under ADR-031 because the valuable boundary is transactional behavior.

**Exercises.** Follow a failed structural snapshot and verify a queued write is
rejected until recovery, then trace a stale page PATCH token after a CRDT or
full-replacement edit. Reconcile a local edit against a remote reorder and
explain when confirmation reports an order conflict. Finally compare a remote
save's full-workspace bytes with its confirmation response and inspect how
`RemoteState.confirmation_cursor` prevents a full reset unless required.


## 32. R32: confirmation completeness, monotonic state and recovery evidence

**Problem.** R32 reproduced sequences where individually correct features
combined badly: a structural confirmation omitted trashed descendants, a
workspace replacement regressed a page edit token, restoring a child under a
trashed parent created an unrestorable backup, repeated confirmation erased an
unresolved conflict, KeepRemote kept a remotely deleted page, and a Tokio task
shutdown dropped synchronous PostgreSQL clients inside the runtime.

**Mechanism.** Each committed write records its `WorkspaceMutationPlan` page
scope by collaboration sequence; incremental confirmation unions that scope,
recomputes the reconstructed digest and fails closed to full snapshots on
mismatch, advancing the remote cursor only after verified install. The server
normalizes page edit revisions from the persisted baseline. Restore activates
required trashed ancestors; `WorkspaceIntegrity` validates page IDs, parents,
cycles, trash coherence and markers across replacement, import, snapshot and
restore, and backup validates semantics before publishing. Conflicts persist
across confirmations with base/local/remote/revision context until explicit
resolution; a pure resolver updates only conflicted fields/blocks/order/
entities/deletion, verifies postcondition and integrity, preserves independent
edits and uses fresh save-as-copy identities. Conventional conflict UI,
AccessKit tree/actions and keyboard shortcuts share the same policy. E2EE
conflict drafts are stored as ciphertext-only private blobs and restored after
restart. PostgreSQL pools defer connection drops to a standard thread when
inside Tokio; node smoke preserves numbered logs and fails on panics. Evidence
bundles bind physical/operational summaries and logs to exact package hashes.

**Where to read.** [`crates/ion-model/src/diff.rs`](../crates/ion-model/src/diff.rs),
[`crates/ion-model/src/workspace.rs`](../crates/ion-model/src/workspace.rs),
[`crates/ion-model/src/integrity.rs`](../crates/ion-model/src/integrity.rs),
[`src/server.rs`](../src/server.rs),
[`src/server/handlers/shared.rs`](../src/server/handlers/shared.rs),
[`src/ui/apply/workspace.rs`](../src/ui/apply/workspace.rs),
[`src/ui/conflict_view.rs`](../src/ui/conflict_view.rs),
[`src/ui/accessibility.rs`](../src/ui/accessibility.rs),
[`src/e2ee.rs`](../src/e2ee.rs),
[`src/ui/e2ee/editor.rs`](../src/ui/e2ee/editor.rs),
[`src/store/pool.rs`](../src/store/pool.rs),
[`scripts/smoke_android_node.py`](../scripts/smoke_android_node.py),
[`scripts/evidence_bundle.py`](../scripts/evidence_bundle.py),
[`tests/workspace_sequences.rs`](../tests/workspace_sequences.rs).

**Limits.** Benchmarks and rehearsals are host-local evidence. Windows native
installation, independent cryptographic audit, full external rolling/recovery
drills and repeating historical manual Android interaction rows on a future
release candidate remain external checks. `ion-storage` stays deferred.

**Exercises.** Trash a parent and request incremental confirmation; explain how
the mutation plan includes the descendant and why digest verification guards
the cursor. Replace a workspace with a historical edit token and verify the
next stale PATCH. Resolve a remote deletion and a title conflict without losing
an independent block edit. Finally trace a Postgres pool drop inside a Tokio
runtime and explain why deferred disposal is required.


## 33. R33: mutation authority, evidence integrity and operational recovery

**Problem.** R33 combined individually plausible mutations into invalid
hierarchies and stale responses: create/move admitted trashed parents, PATCH
could alter structural fields, recreated page ids reused old edit revisions,
duplicates/imports and no-op patches returned non-normalized revisions, and
conflict summaries projected wrong values or offered save-as-copy for
workspace-only conflicts. E2EE pending copy cleanup could discard recovery
state before durable confirmation, MLS recipients lacked a local draft key, and
stable encrypted frames re-read private storage. Published evidence accepted
failed statuses, overwrote previous runs and included raw device logs; R32's
raw evidence also broke committed whitespace checks. Current-build Android
pending-edit/conflict behavior, adapter-sequence coverage, large E2EE/confirmation/
subtree benchmarks and maintenance/worker/prolonged-outage recovery were not
yet evidenced.

**Mechanism.** Shared `prepare_page_mutation`/revision normalization validates
parents and structural candidates through `WorkspaceIntegrity` and normalizes
responses before outcome/persistence. `CollabState.page_revision_tombstones`
keeps deleted revisions monotonic. E2EE conflict storage keeps an encrypted
pending copy record indexed by original page until the copy revision is
confirmed, with a device-local recovery key for MLS recipients; per-page lookup
states/cached key avoid stable-frame private reads and wait for catalog load.
Typed `ConflictTarget` drives comparison values across UI and AccessKit, with
SaveAsCopy capability gating. Evidence binding requires protocol v1, successful
status and all required checks, filters/sanitizes public logs/paths and stages
run directories atomically; raw R32 evidence was removed from the current tree
with history rewrite left explicit. The physical Android script drives a
disposable self-hosted server and controllable loopback proxy; the shared
36-step sequence runs over memory, SQLite, HTTP and PostgreSQL; release
benchmarks cover encrypted editor frames, accumulated confirmations and large
subtrees; and the multi-node rehearsal verifies periodic maintenance, expired
worker takeover and a full-cluster prolonged outage.

**Where to read.** [`src/server/mutation.rs`](../src/server/mutation.rs),
[`crates/ion-model/src/integrity.rs`](../crates/ion-model/src/integrity.rs),
[`crates/ion-model/src/diff.rs`](../crates/ion-model/src/diff.rs),
[`src/e2ee.rs`](../src/e2ee.rs),
[`src/ui/e2ee/editor.rs`](../src/ui/e2ee/editor.rs),
[`scripts/evidence_bundle.py`](../scripts/evidence_bundle.py),
[`scripts/android_physical_edit_protocol.py`](../scripts/android_physical_edit_protocol.py),
[`tests/common/sequence.rs`](../tests/common/sequence.rs),
[`tests/release_perf.rs`](../tests/release_perf.rs),
[`tests/multi_node_postgres/ownership.rs`](../tests/multi_node_postgres/ownership.rs),
[`scripts/smoke_multi_node.py`](../scripts/smoke_multi_node.py).

**Limits.** Measurements and rehearsals are host-local evidence. Windows native
installation, independent third-party cryptographic audit and environments
outside the recorded host remain unverified; historical manual Android rows
remain historical beyond current automated protocols. Raw R32 evidence remains
in prior local commit history until explicit rewrite authorization.

**Exercises.** Reject a PATCH carrying `parent` and a create under a trashed page,
then recreate a deleted page id and verify its revision starts above the
tombstone. Restart with an encrypted pending conflict copy and explain why
lookup waits for catalog pages before consuming the one-shot index check.
Trigger evidence bind with failed status/missing checks and observe rejection,
then bind two runs and verify prior run preservation. Finally inspect the
physical protocol summary, the 36-step adapter matrix and the multi-node
prolonged-outage scenario to identify which guarantees are asserted versus
merely printed.
