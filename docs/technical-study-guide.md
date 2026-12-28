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
- [`spec/spec-268-incremental-block-snapshots.md`](../spec/spec-268-incremental-block-snapshots.md)
  and [`spec/spec-246-copy-on-write-persistence-snapshots.md`](../spec/spec-246-copy-on-write-persistence-snapshots.md)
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
  [`src/server/persistence.rs`](../src/server/persistence.rs) using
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
- [`docs/adr-002-architecture-guidelines.md`](adr-002-architecture-guidelines.md)
  and [`docs/adr-004-modularization-decision.md`](adr-004-modularization-decision.md)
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
workspace snapshots. Legacy JSON profiles (`workspace.json`, `collab.json`,
`workspaces.json` and optional `collab.history`) are migrated on first open
only after byte-preserving `.pre-sqlite.bak` backups are created; a failed
migration removes the new database and keeps the originals. Explicit JSON
paths remain supported for compatibility and tests. The catalog is owned by
the desktop session layer ([`src/app/desktop_session.rs`](../src/app/desktop_session.rs));
the UI only submits a snapshot or proposed selection and observes publication
status. `CatalogWriter` abstracts the write target so tests can pause/fail
catalog writes without real filesystem tricks.

**SQLite shape.** `SqliteStore` in [`src/store/sqlite.rs`](../src/store/sqlite.rs)
normalizes pages and blocks into `workspace_pages`/`workspace_blocks`, stores
workspace metadata and collaboration metadata as JSON, and stores page-history
revisions incrementally in `collab_versions` (spec-286). A snapshot commit
uses one transaction. Legacy collaboration JSON with embedded versions loads
unchanged and migrates into rows on the next persist.

**Ordered background persistence.** The JSON desktop writer runs on a bounded
background worker ([`src/server/persistence.rs`](../src/server/persistence.rs)).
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
`PageSnapshot` ([`src/collab/page_snapshot.rs`](../src/collab/page_snapshot.rs)).
The first full encoding happens on save/API serialization; encoding failures
return `SnapshotEncodingError` explicitly and are never cached as empty JSON.
The SQLite adapter stores each version as a row, pruning with the 50-version
per-page policy in the same transaction.

**Failure and recovery.** If a local profile cannot be opened, the desktop
opens an explicit memory-only temporary workspace, preserves the original
files, offers a recovery-copy export and can retry local storage. Closing with
unexported temporary edits requires an explicit discard.

### Where to read

- [`docs/persistence-integrity.md`](persistence-integrity.md) — atomic writes,
  failure reload, SQLite schema and backup/restore.
- [`src/store.rs`](../src/store.rs) — ports and JSON adapters.
- [`src/store/sqlite.rs`](../src/store/sqlite.rs) — normalized schema and
  incremental versions.
- [`src/server/persistence.rs`](../src/server/persistence.rs) — worker,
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
  deployment described in the [multi-node guide](multi-node.md).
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

- [`docs/adr-018-desktop-lifecycle.md`](adr-018-desktop-lifecycle.md) — save
  and transition guarantees.
- [`src/ui/transition/`](../src/ui/transition/mod.rs) — state, coordinator,
  presentation and recovery.
- [`src/ui/temporary_workspace.rs`](../src/ui/temporary_workspace.rs) —
  memory-only banner, recovery export and retry.
- [`tests/ui.rs`](../tests/ui.rs) — structural save/close deadlines, failed
  local close, temporary editor, delayed import, held workspace switch,
  stopped worker recovery.
- [`spec/spec-260-temporary-workspace-recovery.md`](../spec/spec-260-temporary-workspace-recovery.md)
  through
  [`spec/spec-281-transition-coordination-extraction.md`](../spec/spec-281-transition-coordination-extraction.md).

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
- **Email and browser push:** optional authenticated providers
  (`src/server/email_notifications.rs`, `weekly_digest.rs`,
  `browser_push.rs`); delivery is access-checked and independent of comment
  creation.

### Where to read

- [`docs/api-contract.md`](api-contract.md) — routes, envelopes, errors,
  WebSocket messages.
- [`src/server/routes/policy.rs`](../src/server/routes/policy.rs) — one
  declarative policy table for capability, limits and route flags.
- [`src/server/persistence.rs`](../src/server/persistence.rs) and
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
- [`spec/spec-042-yrs-crdt-merge.md`](../spec/spec-042-yrs-crdt-merge.md),
  [`spec/spec-043-client-yrs-and-awareness.md`](../spec/spec-043-client-yrs-and-awareness.md),
  [`spec/spec-134-crdt-structure-properties-rows.md`](../spec/spec-134-crdt-structure-properties-rows.md),
  [`spec/spec-135-desktop-crdt-operations.md`](../spec/spec-135-desktop-crdt-operations.md).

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

[ADR-024](adr-024-authoritative-mutation-and-delivery.md) explains why a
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
- The browser UI (`/app`) connects to the WebSocket change feed/presence with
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
- [`spec/spec-183-anchor-rebase-block-undo-and-async-persistence.md`](../spec/spec-183-anchor-rebase-block-undo-and-async-persistence.md).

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
- [`spec/spec-257-desktop-visual-regression-matrix.md`](../spec/spec-257-desktop-visual-regression-matrix.md),
  [`spec/spec-271-development-component-gallery.md`](../spec/spec-271-development-component-gallery.md),
  [`spec/spec-272-desktop-visual-accessibility-matrix.md`](../spec/spec-272-desktop-visual-accessibility-matrix.md).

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
| Local persistence | `server/persistence.rs` | JSON/SQLite write jobs, full snapshots, flushes | `LocalSave` polls barrier results; catalog publication follows confirmation |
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

- [`docs/persistence-integrity.md`](persistence-integrity.md),
  [`docs/adr-018-desktop-lifecycle.md`](adr-018-desktop-lifecycle.md),
  [`docs/security-assurance.md`](security-assurance.md).
- [`tests/persistence.rs`](../tests/persistence.rs),
  [`tests/remote.rs`](../tests/remote.rs),
  [`tests/ui.rs`](../tests/ui.rs) (delayed/held storage and workers).

## 12. Spec-Driven and Test-Driven development in this project

### Mechanism

The project treats specifications, tests and documentation as first-class
artifacts:

- `spec/spec-NNN-*.md` records purpose, evidence, Given/When/Then acceptance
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
  records current/historical results in `docs/performance-roadmap.md` before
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

- [`docs/clean-room.md`](clean-room.md) and
  [`docs/api-observations.md`](api-observations.md) — evidence levels and
  boundaries.
- [`docs/public-api-analysis.md`](public-api-analysis.md) — public API
  comparison and v2 roadmap, including why v2 is intentionally additive.
- [`docs/api-contract.md`](api-contract.md) — implemented routes, DTOs,
  status codes, WebSocket messages.
- [`tests/contract.rs`](../tests/contract.rs), [`tests/routes.rs`](../tests/routes.rs),
  [`tests/web.rs`](../tests/web.rs).

A useful exercise is to pick one v2 resource and write a compatibility matrix:
request payload, response shape, pagination behavior, error taxonomy, auth and
rate-limit behavior; then verify each entry against those tests.

## 14. Suggested eight-week study plan

This is a suggestion; adapt it to your background. For each week, build a
small artifact or write an explanation without AI assistance.

| Week | Focus | Practical exercise | Read first |
| ---- | ----- | ------------------ | ---------- |
| 1 | Rust ownership, borrowing, traits, errors | Reimplement a tiny `Page`/`Block`-like copy-on-write type and a trait-based client in a scratch crate | `model/page.rs`, `model/block.rs`, `client/mod.rs` |
| 2 | Architecture and dependency inversion | Add a new in-memory store adapter in a branch and wire it via tests; write down which layers stayed unchanged | `app.rs`, `store.rs`, `docs/architecture.md`, `tests/architecture.rs` |
| 3 | Concurrency and async | Add a test proving a paused worker keeps the frame responsive; explain `mpsc`, `SyncSender`, `tokio::spawn_blocking` | `server/persistence.rs`, `ui/remote_worker.rs`, `tests/persistence.rs` |
| 4 | CRDT fundamentals | Create two independent `yrs::Doc`s, sync state vectors, apply concurrent edits and assert convergence | `tests/crdt.rs`, `src/server/crdt.rs`, `spec/spec-042-*`, `spec/spec-134-*` |
| 5 | Distributed systems behavior | Simulate disconnect/resync, duplicate messages and out-of-order updates in a small test or scratch project | `server/realtime.rs`, `remote/realtime.rs`, `tests/realtime.rs` |
| 6 | egui immediate mode | Build a custom egui widget with state, keyboard focus, accessibility and a headless test | `ui/app.rs`, `ui/widgets/`, `tests/visual_matrix.rs`, `docs/ui-guidelines.md` |
| 7 | Text editing and anchors | Extend `TextEdit`/anchor tests with Unicode combining marks or emoji; explain the chosen policy | `model/text_edit.rs`, `tests/comments.rs`, `ui/crdt.rs` |
| 8 | API contract and release engineering | Build a small compatibility matrix for one resource; run `scripts/quality.ps1` and trace a release workflow job | `docs/api-contract.md`, `.github/workflows/release.yml`, `docs/deployment.md` |

### A reusable reading method for any feature

For each feature you study, write six short answers:

1. What problem does it solve?
2. Why was this design chosen?
3. What alternatives exist (and why not)?
4. What are its limits and failure modes?
5. How is it tested and proven?
6. Which invariant would break first if I changed it carelessly?

### Good article/teaching topics discoverable in this code

- “Same app, with and without a server”: `Client<A: WorkspaceApi>` and
  `WorkspaceServer` behind local/remote adapters.
- “Why an immediate-mode desktop app still needs an architecture”: `ViewState`
  + `Command` + `apply` + pure rendering.
- “CRDTs are not just text”: Y.Text vs Y.Map registers for structure,
  properties and database rows.
- “Two notions of time in a collaborative app”: REST `?since=` sequence cursor
  vs Yrs state vector.
- “Comments that survive edits”: `TextEdit` and anchor rebasing, including
  Unicode caveats.
- “Durability is a UI problem”: durability barriers, save status, catalog
  publication, temporary workspace recovery and stopped workers.
- “Backpressure without freezing the frame”: bounded queues, pending CRDT
  updates and admission slots.
- "How architectural tests keep a growing codebase honest": `tests/architecture.rs`
  and spec-driven review loops.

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
  [`src/server/persistence.rs`](../src/server/persistence.rs),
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
HTTP rehearsal in `scripts/smoke-rolling-migration.ps1` (specs 485, 496, 501).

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
`tests/postgres_perf.rs` and `docs/performance-roadmap.md` (specs 493, 495).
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
  [ADR-026](adr-026-publication-identity-retention.md) and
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
  and [`src/server/persistence.rs`](../src/server/persistence.rs).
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
  benchmark; [`scripts/check-whitespace.ps1`](../scripts/check-whitespace.ps1)
  and [`tests/docs.rs`](../tests/docs.rs) - committed-range gate checks.
- [distributed-systems-correctness skill](../.agents/skills/distributed-systems-correctness/SKILL.md),
  [specs 539-554](../spec/README.md), [performance roadmap section 4.11](performance-roadmap.md)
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
record the passing run. Compare specs 558, 496, 501 and `docs/multi-node.md`.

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
  [performance roadmap section 4.11](performance-roadmap.md) and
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
Exact diagnostic runs are recorded in `docs/performance-roadmap.md` section 21.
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
  [performance roadmap](performance-roadmap.md) and
  [current open findings](review-response.md#current-open-findings).
- Exercise: edit one page on node B and inspect the delta loaded by node A
  (one changed page, zero full loads); then write a cloned workspace full
  snapshot and observe unchanged block rows keep their JSON bytes.

## 15. Quick file map

| Question | Start here |
| -------- | ---------- |
| How are client calls abstracted? | [`src/client/mod.rs`](../src/client/mod.rs), [`src/server.rs`](../src/server.rs) |
| How do I recover uploads as well as SQLite data? | [Bundle publication](../src/ops/workspace_bundle.rs), [restore tests](../tests/release.rs), [operator commands](deployment.md) |
| How does a desktop session remember its token? | [Session metadata](../src/remote/session.rs), [native and fallback stores](../src/credential_store.rs) |
| Where are active risks recorded? | [Current open findings](review-response.md#current-open-findings), [multi-node readiness](multi-node.md) |
| How do cleanup identity, recovery and maintenance budgets work? | [Section 20](#20-seventeenth-review-lessons-compensation-identity-bounded-cleanup-and-maintenance-budgets), [`ownership.rs`](../src/cluster/postgres/ownership.rs), [spec 542](../spec/spec-542-shared-bounded-ownership-cleanup.md) |
| How are the residual coordination, durable cleanup and maintenance items closed? | [Section 21](#21-closing-residuals-lock-free-coordination-durable-compensation-and-scheduled-maintenance), [specs 555-558](../spec/README.md) |
| How are the live performance residuals (deltas, COPY, CRDT generations) closed? | [Section 22](#22-closing-the-live-performance-residuals-page-deltas-baseline-copy-reuse-and-in-place-crdt-updates), [specs 559-560](../spec/README.md) |
| How is persistence injected? | [`src/app.rs`](../src/app.rs), [`src/store.rs`](../src/store.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs) |
| How does the server handle HTTP? | [`src/server/web/`](../src/server/web/mod.rs), [`src/server/routes/`](../src/server/routes.rs) |
| How does CRDT sync work? | [`src/server/crdt.rs`](../src/server/crdt.rs), [`src/ui/crdt.rs`](../src/ui/crdt.rs), [`tests/crdt.rs`](../tests/crdt.rs) |
| How does WebSocket/reconnect work? | [`src/server/realtime.rs`](../src/server/realtime.rs), [`src/remote/realtime.rs`](../src/remote/realtime.rs), [`tests/realtime.rs`](../tests/realtime.rs) |
| How does the desktop render and handle input? | [`src/ui/app.rs`](../src/ui/app.rs), [`src/ui/render/`](../src/ui/render.rs), [`src/ui/apply/`](../src/ui/apply.rs) |
| How are recovery/transitions modeled? | [`src/ui/transition/`](../src/ui/transition/mod.rs), [`tests/ui.rs`](../tests/ui.rs) |
| How are anchors/comments rebased? | [`crates/ion-model/src/text_edit.rs`](../crates/ion-model/src/text_edit.rs), [`tests/comments.rs`](../tests/comments.rs) |
| How is history stored and persisted? | [`src/collab/page_snapshot.rs`](../src/collab/page_snapshot.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs), [`docs/performance-roadmap.md`](performance-roadmap.md) |
| How does the domain crate boundary work? | [`crates/ion-model/Cargo.toml`](../crates/ion-model/Cargo.toml), [`src/model.rs`](../src/model.rs), [spec 595](../spec/spec-595-cargo-workspace-model-crate.md) |
| How is the default desktop profile migrated to SQLite? | [`src/app.rs`](../src/app.rs), [`src/store/sqlite.rs`](../src/store/sqlite.rs), [spec 594](../spec/spec-594-sqlite-default-desktop.md) |
| How does the optional E2EE vault work? | [`crates/ion-model/src/crypto.rs`](../crates/ion-model/src/crypto.rs), [`tests/crypto.rs`](../tests/crypto.rs), [spec 596](../spec/spec-596-e2ee-vault.md) |
| How do I prepare for interviews using this project? | [Section 23](#23-from-portfolio-project-to-demonstrated-engineering-knowledge) |
| How is the process documented and reviewed? | [`AGENTS.md`](../AGENTS.md), [`spec/README.md`](../spec/README.md), [`docs/review-response.md`](review-response.md) |

Keep this guide close to the code: when a design changes, update the spec,
the test and the corresponding section here alongside
[`docs/architecture.md`](architecture.md).

## 23. From portfolio project to demonstrated engineering knowledge

This chapter turns the project into a study programme for interviews and
professional growth. The point is not to memorise the roughly 90,000 lines of
Rust: it is to be able to explain why the main mechanisms exist, reproduce
their evidence, diagnose failures and choose among alternatives without
leaning on an AI assistant. Use the chapters above for mechanisms and this
chapter for the learning process.

### 23.1 A growth narrative across three projects

A portfolio is more convincing when it shows expanding scope rather than three
unrelated applications:

| Project | Stack | What it demonstrates |
| --- | --- | --- |
| Mood Tracker | React Native, Expo, TypeScript | Mobile development, reusable components, local persistence and data visualisation |
| TCG Matchmaker | Vue, Quasar, Hono, Supabase, PostgreSQL | Full-stack business rules, geolocation, infrastructure and early Spec-Driven Development |
| Ion of Notes | Rust, egui, Axum, Yrs, PostgreSQL, Redis | Systems architecture, concurrency, communication protocols, distributed consistency and reliability engineering |

The narrative is: frontend and product experience first, then full-stack
ownership, then systems engineering. Do not erase the earlier frontend work to
start over as a "Rust developer". The combination of UX/frontend, backend and
increasingly deep systems knowledge is the differentiator.

### 23.2 Five levels of learning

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

For interviews, levels 3–5 matter most. Being able to say "I used `Arc<Mutex<_>>`"
is level 1. Explaining why the lock is held for only one mutation and why the
persistence worker is outside it, then writing a contention test, is level 4.
Choosing between a lease, a fencing check and a database unique constraint with
explicit failure modes is level 5.

Use AI as reviewer and pair, not as a substitute for understanding: write an
exercise yourself first, then ask the assistant to critique it and write
regression tests.

### 23.3 Self-assessment: eighteen interview questions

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

### 23.4 Answers with project evidence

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
explicit about that trade-off in an interview; "avoid split-brain" does not
mean "we implemented consensus".

#### 12. Why offer SQLite and PostgreSQL?

SQLite is embedded, zero-ops and fast for local/single-node self-hosting; it
runs inside the same binary and needs only a file/volume. PostgreSQL is for
multi-node deployments and heavier concurrent workloads, providing row locks,
repeatable-read snapshots, advisory locks and COPY staging. Both implement the
same ports, so server use cases do not change. SQLite is now the default
desktop profile as well, with legacy JSON migration and backups. The adapters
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
`src/server/persistence.rs` with the failure tests in `tests/persistence.rs`.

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
guidance in `docs/security-hardening.md` explains the operator boundary.

### 23.5 A learning laboratory: independent experiments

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

### 23.6 Public evidence: write and explain

Publishing a large repository is less persuasive than documenting concrete
investigations. Each article below can be built from specs, tests and the
study guide:

| Article | Competence demonstrated | Evidence to link |
| --- | --- | --- |
| How I built a collaborative workspace in Rust | Architecture, ports/adapters, composition root | `docs/adr-002`, `docs/architecture.md`, `tests/architecture.rs` |
| How two users edit the same page simultaneously | CRDTs, state vectors, convergence | `tests/crdt.rs`, `tests/ui_crdt.rs`, `src/server/crdt.rs` |
| What I learned implementing failover and fencing tokens | Distributed systems, leases, clocks, transactions | `src/cluster/postgres/`, `tests/multi_node_postgres/`, sections 16–20 |
| How I reduced write amplification in PostgreSQL | Performance engineering, measurement method | sections 17 and 22, `docs/performance-roadmap.md`, `tests/postgres_perf.rs` |
| Why I chose egui instead of Electron | Product engineering and trade-offs | V1 constraints, `docs/adr-001`/`adr-002`, `docs/ui-guidelines.md`, `tests/visual_matrix.rs` |
| How I use SDD and TDD with AI agents | Engineering methodology | `spec/`, `tests/`, `docs/contributor-guide.md`, `AGENTS.md`, review ledger |
| What I discovered dogfooding a conlang | Quality, UX, real user feedback | `docs/dogfooding.md`, `docs/android-physical-validation.md`, incident write-ups |

#### Reproducing the large-workspace benchmark case study

A strong portfolio example is not "3,134 ms became 426 ms"; it is explaining
how the number can be trusted and what changed.

The recorded diagnostic comparison in `docs/performance-roadmap.md` (sections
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

Limits to state when presenting it: the numbers are debug-profile diagnostics
from a recorded Windows host, allocation is not resident memory, snapshot
hydration still allocates roughly 286–292 MB at 50,000 blocks, and the result
does not prove Ion is faster than other applications. To make a professional
claim: rerun the exact fixture on the same hardware in release mode with
alternating runs, publish the artifacts and environment, and use the
[benchmark protocol](benchmarking.md). Alternatives considered were scoped page
writes (already flat), server-side row diff, COPY staging, and baseline byte
reuse; the trade-off is that changed blocks still pay one serialization and
full history reconstruction still costs a complete projection when recovery
requires it.

### 23.7 Dogfooding as real engineering experience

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
artifact. This is closer to professional engineering than adding features
without operational evidence. The operational safety rules (single-node,
SQLite, complete backups including uploads, independent Markdown exports,
disposable workspaces for destructive tests) are in
[the dogfooding runbook](dogfooding.md).

### 23.8 Job targets and honest AI collaboration

| Area | Recommendation |
| --- | --- |
| Frontend Engineer | High priority |
| Full-stack Engineer | High priority |
| Software Engineer | High priority |
| AI-assisted Software Engineer | High priority |
| Rust Developer | In development |
| Backend Engineer | In development |
| Platform Engineer | Future goal |
| Distributed Systems Engineer | Future goal |

Do not discard frontend experience to restart as a Rust-only candidate. The
differentiator is the combination of design/UX, frontend, backend and growing
systems architecture experience.

Be transparent about AI collaboration. Prefer a statement like: "I developed a
collaborative Rust workspace using an AI-assisted, spec-driven engineering
process with regression tests, architectural decisions, code review and
reproducible benchmarks." Avoid "I asked an AI to make a Notion alternative."
Do not claim manual authorship of agent-generated code; demonstrate what you
can specify, understand, evaluate, correct and maintain. In interviews, bring a
small diagram, a failed test, a benchmark artifact and a trade-off decision you
can defend without the assistant.

### 23.9 Twelve-week study plan

Use this as a discipline of reading code, hands-on experiments and oral
explanation. The existing eight-week plan in section 14 is a shorter variant;
this one goes deeper into concurrency and distributed systems.

| Weeks | Focus | Practical output | Read first |
| --- | --- | --- | --- |
| 1–2 | Rust ownership, borrowing, traits, errors | Scratch CoW page/block type, generic client, custom error enum and tests | `crates/ion-model/src/page.rs`, `block.rs`, `src/client/mod.rs`, `src/auth.rs` |
| 3–4 | Hexagonal architecture and client/server flow | Trace one edit end-to-end on paper; add an in-memory store adapter in a scratch branch and explain which layers changed | `src/app.rs`, `src/server.rs`, `src/store.rs`, `docs/architecture.md` |
| 5–6 | Tokio, WebSocket and concurrency | Echo/broadcast WebSocket server with reconnect and cursor; measure a blocked lock vs a channel handoff | `src/server/web/websocket.rs`, `src/server/web/mod.rs`, `src/remote/realtime.rs`, `src/ui/remote_worker.rs` |
| 7–8 | CRDTs, Yrs and eventual consistency | Counter or text convergence exercise; trace state vector vs event cursor vs checkpoint generation | `src/server/crdt.rs`, `src/ui/crdt.rs`, `tests/crdt.rs`, `tests/ui_crdt.rs`, `spec/spec-042-*`, `spec/spec-563-*` |
| 9–10 | PostgreSQL, transactions, locks and coordination | Two-process lease/fencing experiment; inspect row locks and bounded cleanup; run opt-in cluster tests if Docker/PostgreSQL is available | `src/store/postgres/`, `src/cluster/postgres/`, `tests/multi_node_postgres/`, sections 16–21 |
| 11–12 | Performance, observability and security | Reproduce a benchmark scenario and write a protocol-compliant report; audit a webhook URL against SSRF; exercise Argon2id and E2EE vault errors | `docs/benchmarking.md`, `docs/performance-roadmap.md`, `docs/security-hardening.md`, `src/webhooks.rs`, `crates/ion-model/src/crypto.rs` |

For every week, finish with a 10-minute explanation without consulting the AI
and one small test or artifact you wrote yourself.

### 23.10 How to use the guide while studying

For each feature or review round, write six answers before opening the AI:

1. What problem does it solve?
2. Why was this design chosen?
3. What alternatives existed and why were they rejected?
4. What are the limits and failure modes?
5. How is it tested and proven?
6. Which invariant breaks first if I change it carelessly?

Then use the AI to challenge your answers, look for counterexamples and propose
regression tests. This keeps the tool in the reviewer/accelerator role while the
understanding, decisions and diagnosis remain yours.

### 23.11 Recent architecture additions and where to read them

- **Default desktop SQLite and migration:** `src/app.rs`,
  `src/app/desktop_session.rs`, `src/store/sqlite.rs` schema v6,
  `tests/app.rs`, `tests/sqlite_store.rs`, `spec/spec-594-sqlite-default-desktop.md`.
- **Independent domain crate:** `crates/ion-model/Cargo.toml`,
  `crates/ion-model/src/`, `src/model.rs` facade, `tests/architecture.rs`,
  `spec/spec-595-cargo-workspace-model-crate.md`.
- **End-to-end encrypted vault:** `crates/ion-model/src/crypto.rs`,
  `tests/crypto.rs`, `src/server/handlers/shared.rs`,
  `src/server/routes/policy.rs`, `spec/spec-596-e2ee-vault.md`; remember that
  collaborative plaintext search/CRDT features are separate from the opaque
  encrypted snapshot mode.
- **Typed databases, formulas, rollups, OpenAPI, tokens and SDKs:** specs
  574–593 and the corresponding sections in `docs/architecture.md`,
  `docs/api-contract.md`, `docs/security-hardening.md` and `sdk/README.md`.
