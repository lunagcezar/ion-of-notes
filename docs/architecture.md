# Architecture — ion-of-notes

This document explains how the application is structured, why it is structured
that way, and how a change travels through the system. It is the didactic
companion to `AGENTS.md` and the ADRs.

## 1. System context

`ion-of-notes` is a desktop workspace application with a client/server split:

- the **client** is the egui window plus `Client<A: RequestTransport>` (collab methods require `WorkspaceApi`);
- the **server** owns workspace and collaboration state and exposes the same
  contract in-process and through an optional Axum HTTP adapter.

```mermaid
flowchart LR
    User[User] --> Window[egui desktop window]
    Window --> Client[Client of RequestTransport]
    Client --> API[RequestTransport / CollabTransport contract]
    API --> Server[WorkspaceServer]
    Server --> Workspace[(workspace.json)]
    Server --> Collab[(collab.json)]
    Server --> Export[In-memory export tree]
    Client -. remote transport .-> Remote[Self-hosted server]
    Remote -. REST and WebSocket .-> Server
```

The important rule: **the window never mutates server state directly.** It
collects `Command`s, applies them to a local optimistic `Workspace`, and sends
the difference through `Client`.

The desktop session controller handles local profile recovery and remote
connection lifecycle. The server persistence coordinator owns adapter selection,
ordered writes and durability barriers. The desktop keeps its edit baseline
and retains pending changes when a client write fails.
See [Persistence integrity](security/persistence-integrity.md) for the guarantees
and [Review response](review-response.md) for the verification record.

The encrypted desktop editor keeps decrypted pages in a session-owned
projection separate from the conventional workspace. Text edits use the typed
encrypted page API with optimistic revisions. Remote jobs return save
acknowledgments to the same editor that submitted the draft. See
[encrypted desktop editing](security/e2ee.md#edit-encrypted-pages-on-desktop).

## 2. Layers and dependency direction

```mermaid
flowchart TD
    Bootstrap[app.rs composition root] --> Presentation[ui presentation]
    Bootstrap --> Infrastructure[store, server/http, ollama adapters]
    Presentation --> Application[client and server use cases]
    Application --> Domain[model and collab domain]
    Infrastructure --> Application
    Application --> Ports[RequestTransport, CollabTransport, WorkspaceStore, CollabStore]
```

| Layer | Responsibility | Main modules |
| ----- | -------------- | ------------ |
| Domain | entities, invariants, pure rules | `model.rs` (re-exporting the `crates/ion-model` workspace crate), `collab.rs`, `collab/export.rs` |
| Application | use cases, orchestration, contracts | `server/usecases/*`, `server/routes/*`, `client/`, `collab.rs` state methods |
| Infrastructure | filesystem, HTTP, external AI service | `store.rs`, `server/http.rs`, `server/web/`, `remote/`, `ollama.rs` |
| Presentation | window, commands, view state, rendering | `ui.rs`, `ui/*` (`desktop` feature) |
| Bootstrap | compose concrete adapters into the core | `app.rs` |

Dependency direction: `ui → client → server → model`, `server → store`, and
`app` wires everything. `model` and `collab` know nothing about egui, eframe,
JSON files, sockets or the loopback listener.

The presentation stack (`ui`, `screenshot`, `eframe`, `egui`, `image`) is
behind the default-on `desktop` feature (spec-048). The binary and the four UI
test crates declare `required-features = ["desktop"]`; the core test pass uses
`--no-default-features`, so it compiles and links no window code.

### 2.1 Ports and adapters at a glance

| Port | Contract | Adapters |
| ---- | -------- | -------- |
| `RequestTransport` | one REST-shaped request/response | in-process `WorkspaceServer`, Axum adapter, remote REST client |
| `CollabTransport` | CRDT sync/update, realtime subscription, awareness | in-process server, WebSocket remote transport |
| `WorkspaceApi` | composite of both transport ports | every client transport, including test stubs |
| `WorkspaceStore` | load/persist the workspace document | `JsonStore`, `NoStore`, `SqliteStore`, `PostgresStore` |
| `CollabStore` | load/persist collaboration state | `JsonCollabStore`, `NoCollabStore`, `SqliteStore`, `PostgresStore` |
| `SnapshotStore` | commit workspace + collaboration atomically and persist one page/block | `SqliteStore`, `PostgresStore` |
| `AuthStore` | accounts, sessions, session pruning | `NoAuthStore`, `MemoryAuthStore`, `SqliteStore`, `PostgresStore` |
| `RateLimitStore` | shared fixed-window counters | `SqliteStore`, `RedisRateLimitStore` |
| `WebhookSender` | one outbound delivery | ureq/rustls adapter, recording test sender |

Adapters never own business rules; they implement a port the application
declares. New transports or stores are added as new implementations instead of
editing `WorkspaceServer`.

### 2.2 Composition root

`src/app.rs` is the only module that wires concrete adapters into the core:

- chooses JSON, SQLite or PostgreSQL from the CLI/environment;
- loads or seeds the workspace and collaboration documents, failing closed on a
  corrupt document;
- installs the store as workspace/collaboration/auth/snapshot port;
- builds `WorkspaceServer`, then either wraps it in `Client` for the in-process
  window or hands it to the Axum listener for `--serve`;
- seeds the owner account and enables read-snapshot publication for the HTTP
  adapter.

`main.rs` and `bin/ion-of-notes-server.rs` only parse arguments and call this
root; the window and the listener never assemble the object graph themselves.

## 3. Module map

```text
src/
  main.rs            CLI wiring only
  bin/
    ion-of-notes-server.rs  server-only entry point (no desktop feature)
  app.rs             composition root
  app/
    desktop_session.rs local profile, catalog ownership/publication, session
                     handles and remembered remote-session files
  lib.rs             crate facade and re-exports
  model.rs           facade re-exporting the ion-model workspace crate
  collab.rs          accounts, sharing, sync, versions, realtime DTOs
  collab/
    export.rs        markdown/CSV export tree
    page_snapshot.rs lazy page history snapshots with explicit encoding errors
  auth.rs            accounts, Argon2id passwords, sessions, AuthStore port
  crdt_text.rs       shared Yrs block-text walk and projection
  spelling.rs        Spellbook/Hunspell spellchecking and dictionary preferences
  workspace_import.rs document importer (markdown/text/CSV/HTML/PDF/DOCX/EPUB/ZIP)
  store.rs           WorkspaceStore + CollabStore + SnapshotStore + AuthStore
                     ports and JSON adapters
  store/
    sqlite.rs        SQLite adapter for metadata, pages, blocks, collaboration,
                     incremental collab_versions, auth and atomic snapshots
    postgres/        optional PostgreSQL adapter split into migrations, snapshots,
                     initialization, workspace/collaboration rows, fencing,
                     cluster documents and auth modules (feature `postgres`)
    redis_store.rs   optional Redis rate-limit store (feature `redis`, spec-137)
  server.rs          facade: contract DTOs, transport traits, WorkspaceServer state,
                     constructors, persistence and top-level dispatch
  server/
    routes.rs        transport implementations and route facade
    routes/
      v1.rs          legacy v1 adapter over the use cases; session token required
                     when an auth store is configured
      v2.rs          version/auth/limit/capability/authorization pipeline
      capabilities.rs route_capability facade over the policy table
      policy.rs      one RoutePolicy table (capability, limits, flags)
    usecases/        pages, workspace, sharing and comments use cases
                     (typed results)
    handlers/        one module per v2 resource family, all on typed
                     handler errors
    authorization.rs owning-page resolution, resource access and
                     principal-aware workspace/search/sync projections
    authentication.rs bearer/local authentication seam shared by the HTTP adapters
    services/        auth/account/email-token and webhook services (owned
                     AuthService store and WebhookService runtime)
    events.rs        DomainEvent + notify for webhook-emitting writes
    error.rs         HandlerError, HandlerResult and body() for v2 handlers
    response.rs      Envelope/json/error helpers
    persistence.rs   ordered background persistence worker, barriers, reload
    people.rs        workspace invitations, roles and member directory
    email_notifications.rs, weekly_digest.rs
                     optional Resend email/digest and Web Push delivery
    http.rs          loopback listener handoff to the Axum adapter
                     (serve_on / serve_forever)
    web/             Axum/Tokio HTTP + WebSocket adapter for --serve
      mod.rs         router, state, startup, webhook worker, snapshot cache
      http.rs        HTTP translation, snapshot reads and response helpers
      web_app.rs     administrative portal assets and security headers
      assets/        portal.html, portal.js, portal.css
      operations.rs  health, readiness and metrics
      websocket.rs   WebSocket session, tickets and CRDT messages
    realtime.rs      change-feed hub, protocol messages and presence
    crdt.rs          Yrs per-page text documents and projection
    webhook_sender.rs WebhookSender port and ureq/rustls adapter
    url.rs           shared percent-encoding
    pagination.rs    v2 ListResponse, opaque cursors, page_size validation
    limits.rs        plan/request budgets and size checks
    rate_limit.rs    in-process and SQLite-backed rate limiting
  client/            facade over ion-client core plus domain extensions
    mod.rs           Client, constructors, request/pagination plumbing
    pages.rs         workspace, pages and search
    sharing.rs       members, shares, sync and export
    account.rs       account profile, sessions, passwords and preferences
    blocks.rs        block endpoints
    databases.rs     databases, data sources and properties
    views.rs         view endpoints
    comments.rs      comments, users and file uploads
    webhooks.rs      webhook endpoints
    collab.rs        CRDT and realtime transport methods
    retry.rs         RetryPolicy + RetryDecision
  remote/            remote REST/WebSocket transport
    awareness.rs     one-entry pending cursor flushed on reconnect
    mod.rs           RemoteApi, login and transport impls
    session.rs       remembered session persistence
    windows_acl.rs   protected current-user DACL for Windows sessions
    http.rs          ureq agent and request helpers
    realtime.rs      background WebSocket and reconnection
    crdt.rs          CRDT transport methods
  templates.rs       starter template catalog
  ollama.rs          AI assistant adapter
  shortcuts.rs       pure shortcut table
  screenshot.rs      ColorImage -> PNG (desktop feature)
  cli.rs             argument parsing
  i18n.rs            locale switching + dynamic key helper
  ui.rs              UI facade (desktop feature)
  ui/
    commands.rs      Command / NewTabChoice / IconTab / FontStyle
    constants.rs     layout metrics: spacing, sizes, padding, radii, fonts
    view.rs          ViewState + SearchView + SharingView
    input.rs         egui keys -> shortcut actions
    app.rs           IonOfNotesApp shell, grouped runtime state + eframe::App
    apply.rs         facade: apply_commands + shared helpers
    apply/           navigation, library, sharing, blocks, workspace, tabs,
                     ai, settings, page_actions, comments, crdt, server,
                     account, session
    render.rs        render facade
    render/          chrome, sidebar (navigation, tabs, customize, drag/drop,
                     footer, shortcuts, page tree), content, library, database
    render/content/  page, page_comments, blocks, cursors, height index,
                     selection toolbar
    cover/           cover picker and crop/focus actions
    block_selection.rs pure select-all stage and format toggles
    emoji_picker.rs shared page-icon/reaction emoji grid
    dialogs.rs       dialog facade
    dialogs/         settings, sharing, page actions, menus, help,
                     search window, onboarding, templates, workspace,
                     component gallery (debug)
    dialogs/settings_pages/ account, preferences, workspace, people,
                     offline, notifications, dictionaries, imports, ai, server
    widgets.rs       shared surfaces, headers, avatars, picker cells and buttons
    switcher.rs      shared search/new-tab renderer
    page_icon.rs     page-icon catalog/picker/renderer
    search_cache.rs  query/version search cache
    settings_search.rs settings section/row matcher and row table
    invite.rs        invite email parsing/validation
    library_filter.rs Library tab filtering
    edit_queue.rs    commit plan + debounce
    device_preferences.rs persisted per-installation theme, locale and tab prefs
    account.rs, people.rs, notifications.rs, server_status.rs
                     account, people, notification and connection controllers
    imports.rs       non-blocking import parsing + acknowledged reconciliation
    workspace_operation.rs non-blocking import/catalog workspace operations
    temporary_workspace.rs recovery banner, export and local storage retry
    local_save.rs    save feedback and local durability confirmation
    transition/      state, coordinator, presentation and recovery modules
    crdt.rs          client Yrs session, local diff and awareness
```
Workspace crates live beside the root package:

```text
crates/
  ion-contract/         transport-neutral request/response/envelope/error contracts (spec 0655)
  ion-client/           typed core client and request-based resource calls (spec 0657)
  ion-server/           declarative v2 route policy, capabilities, OpenAPI generation and mutation identity contract (specs 0659, 0692)
  ion-e2ee/             device identities, HPKE envelopes, MLS groups/checkpoints and encrypted content helpers (spec 0656)
  ion-model/            domain-only crate (serde/uuid/jiff/base64; no UI, store, server, crypto or async runtime)
    Cargo.toml
    src/
      lib.rs            facade and time helpers (re-exported by src/model.rs)
      block.rs          copy-on-write blocks, kinds and tree helpers
      page.rs           pages, drafts, covers and workspace errors
      workspace.rs      workspace tree, search cache, databases and formula recomputation
      property.rs       typed properties, values and option/page references
      rich_text.rs      rich text, mentions, annotations and equations
      collab_contract.rs shared Access/PageVersion types (spec 0657)
      page_snapshot.rs  lazy page history snapshots (spec 0657)
      database.rs       database/data-source DTOs and table rows
      database_ops.rs   typed schema, row, cell, option, view and relation operations
      decimal.rs        exact fixed-point decimal arithmetic
      formula.rs        safe formula parser/evaluator
      rollup.rs         relation rollup aggregation and cycle detection
      view.rs           saved views, filters, sorts and grouped queries
      dto/              v2 DTO wire shapes
      collab.rs/catalog.rs/comment.rs/diff.rs/file.rs/image_asset.rs/index.rs/seed.rs/settings.rs/text_edit.rs/user.rs
  ion-control files: ion-contract/src/{lib,url}.rs, ion-e2ee/src/{lib,crypto,e2ee,sharing}.rs + e2ee/{checkpoint,managed}.rs,
  ion-client/src/{lib,retry,blocks,databases,e2ee,pages,templates,views}.rs,
  ion-server/src/{lib,policy,capabilities,openapi,mutation}.rs
```

`src/model.rs` is a thin facade re-exporting both `ion-model` (domain data) and
`ion-e2ee` (device identities, envelopes, MLS, encrypted content helpers), so
external tests keep one stable import surface while the compiler enforces
boundaries. `ion-contract` owns transport-neutral requests/responses/envelopes/
errors/URL encoding, `ion-client` owns the typed core client and request-based
modules, and `ion-server` owns declarative route policy/capabilities/OpenAPI.
The root `src/client` facade keeps account/collab/comments/media/sharing/webhook
extensions. Architecture tests guard each crate's dependency direction
(specs 0655–0659).


Deployment files live at the repository root: `Dockerfile` (multi-stage,
server-only build), `compose.yml` (development stack), `compose.prod.yml`
(production app + Caddy TLS + optional backup profile), `.dockerignore`,
`.env.example`, `.env.prod.example`, `docker-bake.hcl` and the Caddyfiles under
`deploy/` (specs 050-056). The Axum adapter exposes `/health`, `/ready` and
`/metrics`.

## 4. Request lifecycle

A click or keystroke does not call the server directly. The UI translates it
into a `Command`, applies the command to local state, and then commits the
difference.

```mermaid
sequenceDiagram
    participant U as User
    participant UI as ui/app + render
    participant CMD as Command queue
    participant CL as Client
    participant SRV as WorkspaceServer
    participant ST as WorkspaceStore
    U->>UI: click or type
    UI->>CMD: push Command
    UI->>CMD: apply_commands
    CMD->>CL: typed method call
    CL->>SRV: ApiRequest
    SRV->>ST: persist snapshot
    ST-->>SRV: io::Result
    SRV-->>CL: ApiResponse envelope
    CL-->>UI: typed result
    UI->>UI: update last_committed
```

### Why commands?

- one input adapter for mouse and keyboard;
- every state change follows the same client-bound path;
- the render modules stay pure and testable;
- undo/redo and persistence can observe a single boundary.

### Read path and snapshots

Read-heavy HTTP routes do not keep the workspace mutex during projection or JSON
serialization:

1. the adapter takes the lock to run version/auth/rate-limit/capability checks
   and to take an `Arc<Workspace>` + `Arc<CollabState>` snapshot;
2. it releases the lock;
3. `ReadView` authorizes and projects, and the response is serialized, outside
   the critical section.

The snapshot is keyed by `workspace.version` and `collab.version`. HTTP writes
publish a new snapshot (CRDT publication is throttled to 250 ms); an in-process
desktop server does not pay that clone. Writes themselves still serialize on the
single workspace mutex (`spec-143`, `spec-150`, `spec-151`).

## 5. Persistence and write path

The default desktop profile and the SQLite server both normalize pages and
blocks into rows, keep collaboration metadata and workspace metadata as JSON,
store page history revisions incrementally in `collab_versions`, and store
desktop catalog metadata/inactive workspace snapshots in
`desktop_catalog`/`desktop_workspace_snapshots` (schema v6). Legacy JSON mode
stores the workspace, collaboration and local desktop catalog as separate
documents behind the same ports (`spec-039`, `spec-133`, `spec-286`,
`spec-594`). PostgreSQL mirrors the workspace SQLite schema (`spec-137`).

```mermaid
flowchart LR
    WS[Workspace state] --> JS[JsonStore]
    CS[CollabState] --> JCS[JsonCollabStore]
    JS --> TMP1[workspace.tmp]
    JCS --> TMP2[collab.tmp]
    TMP1 --> WSF[(workspace.json)]
    TMP2 --> CF[(collab.json)]
```

`store::save` writes a sibling temporary file and moves it into place. A
storage failure is surfaced as an API `500`; it is never silently swallowed.

### Per-page writes and debounce

```mermaid
flowchart TD
    EDIT[UI edit] --> DIFF[last_committed.diff workspace]
    DIFF -->|empty| NONE[no request]
    DIFF -->|page changed| PATCH[PATCH /api/pages/id]
    DIFF -->|add/remove/reorder/settings| PUT[PUT /api/workspace]
    PATCH --> DEB[PendingEdits 250 ms]
    PUT --> DEB
    DEB -->|pause or force flush| SEND[Client request]
    SEND -->|success| COMMITTED[last_committed = workspace]
    SEND -->|failure| RETRY[retry after next debounce]
```

Force-flush points include page/tab switch, reload, new/delete page, reset,
version history/restore, settings change and window close (`on_exit`).

## 6. UI composition

```mermaid
flowchart TD
    APP[IonOfNotesApp] --> STATE[state fields]
    APP --> VIEW[ViewState snapshot]
    APP --> APPLY[apply_commands]
    VIEW --> RENDER[render modules]
    VIEW --> DIALOGS[dialog modules]
    RENDER --> CMDS[Command queue]
    DIALOGS --> CMDS
    CMDS --> APPLY
    APPLY --> CLIENT[Client]
```

`ui.rs` is a facade. `ui/app.rs` owns the state shell and eframe lifecycle;
`ui/apply.rs` owns the `apply_commands` entry point; the `ui/apply/*` family
modules own transitions; render/dialog modules only read `ViewState` and push
`Command`s.

## 7. Collaboration and self-hosted server

The self-hosted API and its adapters are implemented and testable:

```mermaid
flowchart LR
    Desktop[Desktop client] --> REST[REST /api/v1 and /api/v2]
    Desktop --> WS[WebSocket /ws/workspace/id]
    REST --> Auth[Session, capability and page authorization]
    WS --> CRDT[Yrs/CRDT merge and presence]
    Auth --> DB[(JSON or SQLite; optional PostgreSQL)]
    CRDT --> DB
    DB --> Sync[Versioned sync cursor]
    Sync --> Desktop
```

Current state:

- members, groups, shares, sync log and page versions persist in `collab.json`
  by default, or in SQLite with `--database` (spec-039; incremental
  `collab_versions` in spec-286); optional PostgreSQL/Redis adapters exist
  behind features (spec-137);
- `--serve` and the loopback listener use the Axum/Tokio adapter (spec-038,
  spec-378); the hand-written HTTP parser was removed;
- v1 and v2 routes are served through the same `RequestTransport` seam;
  Argon2id accounts, opaque sessions, invite registration, password change and
  owner-driven reset are implemented (specs 039, 152, 155);
- `GET /ws/workspace/{id}` streams the versioned change feed with presence,
  `?since=` resume and single-use tickets (`spec-040`, `spec-148`);
- webhook delivery uses ureq/rustls behind `WebhookSender`; the aggregated
  outbox is persisted, a background worker retries with backoff, and exhausted
  deliveries become dead letters (specs 041/054); SQLite can share rate-limit
  budgets across server instances (spec-041);
- Yrs merges page title, block text, block structure, page properties and
  database row registers server-side and projects them into the durable
  snapshot (specs 042, 134); the desktop editor uses a client Yrs session and
  awareness cursors (specs 043, 135);
- the desktop connects remotely with `--server`/`--token` or Settings -> Server
  (specs 044/045); it remembers the private session token, connects and runs
  CRUD/member-directory work in the background and restores the session on
  startup (specs 055, 132, 251-252); local mode remains the default;
- E2EE native workspaces use revisioned encrypted page snapshots, persistent
  device identities, trusted-device pairing, per-page MLS groups with bounded
  history/readmission/recovery and incremental catalog deltas (specs
  0644–0670, ADR-030). The legacy vault/attachment/sync flows were retired.
- The administrative portal at `/` and `/admin` is a minimal same-origin DOM
  surface over public account/admin APIs; native clients own document editing
  and E2EE. The historical `/app` browser editor was retired by ADR-032
  (specs 0664–0668); egui is not compiled to WebAssembly and no WebView wrapper
  is used.
- email notifications/digests run on the authenticated server behind explicit
  configuration (specs 186-208); browser push and PWA assets were retired
  (spec 0668);
- `GET /api/realtime` returns the realtime contract as data; the embedded
  browser surface is the minimal administrative portal (specs 0664–0668); document editing and E2EE are native-client only
  (specs 153, 189, 190).

## 8. Design principles in practice

### DRY — one source of knowledge

- one `Envelope` helper for every JSON response;
- one `WorkspaceServer::write` path for mutations, version log and persistence;
- one shared search/new-tab renderer (`ui/switcher.rs`);
- one palette for colors/fonts (`ui/palette.rs`);
- one constants module for layout metrics (`ui/constants.rs`);
- one locale key table for core UI copy;
- shared test helpers in `tests/common/mod.rs`.

DRY here means **one rule in one place**, not "make every similar-looking line
shared".

### SOLID — mainly SRP and DIP

- **SRP:** one cohesive responsibility per module; UI state, command
  application, rendering, dialogs and domain are separate.
- **OCP/DIP:** new stores/transports implement `WorkspaceStore`, `CollabStore`,
  `SnapshotStore`, `RequestTransport` or `CollabTransport`; the server does not change.
- **ISP:** ports are tiny (`persist`, `handle`).
- **LSP:** `NoStore`, `JsonStore`, `NoCollabStore`, `JsonCollabStore` and test
  stubs are interchangeable.
- **Selective DDD:** the workspace is one bounded context; invariants live at
  `Workspace`/server boundaries. There is no empty layer scaffold.

### Security boundary

- `AuthStore::requires_auth()` separates the local `NoAuthStore` from
  production-capable stores. v1 and v2 use `authenticate_local_or_session`, so
  a real store requires a session token while local mode resolves the
  in-process owner; `/health` remains public.
- The demo `owner-token` connection is registered only for `NoAuthStore`.
- Session capabilities are derived from the member role, and page access is
  resolved by `WorkspaceServer::page_access` (owner, direct share,
  page-general, workspace-general). See `docs/security/authorization.md`.
- Workspace and collaboration snapshots commit through `SnapshotStore`; SQLite
  uses one transaction and a failed write reloads the durable state. See
  `docs/security/persistence-integrity.md`.
- Webhook targets reject private/loopback/link-local hosts and are resolved
  again before delivery. See `docs/security/security-hardening.md`.

### Clean Architecture

The domain does not depend on infrastructure or presentation. `model` has no
egui/eframe/socket/file types. `collab` has serde DTOs and pure state methods.
Adapters implement the ports; the composition root wires them.

## 9. Where to add a feature

| Change | Start here |
| ------ | ---------- |
| New page/block field | `crates/ion-model/src/page.rs` or `crates/ion-model/src/block.rs` + `docs/data-model.md` + migration test |
| New pure rule | `crates/ion-model/src/*` or `src/collab.rs` + `tests/model.rs`/`tests/collab.rs` |
| New server route/DTO | DTO in `crates/ion-model/src/*`, route in `src/server/routes/v2.rs`, handler in `src/server/handlers/`, policy row in `src/server/routes/policy.rs`, client in `src/client/mod.rs` |
| New persistence backend | implement `WorkspaceStore`/`CollabStore`, wire in `src/app.rs` |
| New UI surface | `ui/commands.rs` + `ui/view.rs` + `ui/apply/<family>.rs` + `ui/render/*` or `ui/dialogs/*` |
| New translation | `locales/*.yml` + `i18n::t("key")` + `tests/i18n.rs` |
| New starter template | `src/templates.rs` + `tests/templates.rs` |
| New visual state | `ION_OF_NOTES_SHOW` preview hook + `--screenshot` |

## 10. Public API alignment roadmap

The B4 review (`docs/research/public-api-analysis.md`, ADR-006) compares our v1 contract
with the public Notion API and schedules the gaps as specs 030-038. The
architecture stays the same: new adapters and DTOs sit behind the existing
ports; v1 routes remain stable.

```mermaid
flowchart TD
    V1[v1 loopback] --> V2[v2 contract]
    V2 --> F[030 versioning, errors, capabilities]
    V2 --> P[031 pagination]
    V2 --> B[032 rich text, blocks]
    B --> D[033 properties, data sources]
    D --> W[034 views]
    V2 --> C[035 comments, users, files]
    V2 --> H[036 webhooks]
    V2 --> L[037 limits]
```

| New concern | Module / port | Notes |
| ----------- | ------------- | ----- |
| Version/errors/capabilities | `crates/ion-contract/src/lib.rs`, `collab.rs` | `ApiError`, `Capability`, `Connection`, `ApiRequest`/`Response`, `Envelope`; no domain dependency |
| Pagination | `server/pagination.rs` | pure cursor codec; opaque to clients |
| Rich text/blocks | `model/rich_text.rs`, `model/block.rs`, `server/handlers/blocks.rs` | `Block.text` migration; block endpoints |
| Properties/data sources | `model/property.rs`, `model/database.rs`, `server/handlers/databases.rs` | `TableRow` migration; `DataSource` schema |
| Views | `model/view.rs`, `server/handlers/views.rs` | filter/sort/config; query pagination |
| Comments/users/files | `model/comment.rs`, `model/file.rs`, `model/user.rs`, `server/handlers/content.rs` | attachments; `FileStore` port |
| Webhooks | `webhooks.rs`, `server/handlers/webhooks.rs` | Persistent outbox, retry worker, dead-letter store |
| Limits | `server/limits.rs`, `server/rate_limit.rs` | policy, not domain rules; in-process limiter behind one decision type |

The v2 work must not break the dependency direction: DTOs stay free of egui and
sockets; the domain does not know HTTP or files; the composition root wires
new stores and delivery workers.

## 11. Known constraints

- The workspace is still small enough for full snapshots on structural
  changes; per-page and per-block writes plus debounce reduce the common case.
- `ui/apply.rs` is the single `apply_commands` entry point; the command
  families live in `ui/apply/*` and `CommandFamily` is the routing table. The
  flush and lock classifications remain on `Command`, so a new variant has one
  source of truth.
- Real-time collaboration runs through the WebSocket change feed and Yrs text
  merge (specs 040 and 042); the desktop client uses its own Yrs session and
  awareness cursors (spec 043), and the server uses single-use socket tickets
  (spec-148).
- Accounts, Argon2id sessions, invite registration, password change and owner
  reset are implemented (specs 039, 152); the remote desktop transport and login
  UI are implemented (specs 044, 045).
- v1 and v2 adapt the same `server/usecases` functions; v2 no longer rewrites
  routes into v1. `route_capability` is the single capability table and is
  covered by `tests/contract.rs` (spec-047).
- The container runs the server-only `ion-of-notes-server` binary built with
  `--no-default-features`; the desktop binary is not containerized. The
  `ion-data` volume holds the SQLite state, and `SIGTERM` is a graceful
  shutdown (spec-050). The Compose stack binds loopback by default, uses a
  read-only root, drops capabilities and keeps `no-new-privileges`; TLS,
  backups and upgrades are operator concerns documented in
  `docs/operations/deployment.md` (spec-051).
- The Library More menu and page-action placeholders still contain
  presentation-only views.
- Inline comments render block-anchored threads and can create/delete them from
  the page panel (specs 131, 136).
- The v2 **foundation and resource families** exist (specs 030-038, 115-153):
  `/api/v2`, version/auth/capability checks, structured errors, request IDs,
  cursor list envelopes, rich text, block metadata/children, typed properties,
  databases, data sources, views, comments, users, file uploads, signed webhook
  delivery, the operational limits/retry contract, the Axum production HTTP
  adapter, SQLite-backed accounts/sessions, the WebSocket change feed, TLS
  webhook delivery, shared SQLite/Redis rate limits, Yrs CRDT merge,
  client-side awareness cursors, the remote desktop transport, the server login
  UI, the administrative portal, account lifecycle, the E2EE snapshot/MLS
  lifecycle and the versioned read snapshot.

### 11.1 Refactoring status

Implemented: central route policy, shared CRDT text helpers, sidebar
decomposition, pipeline stages, transport segregation, resource-oriented client
modules, web adapter split, typed handler errors, search state/view,
per-block SQLite persistence and the read snapshot.

`AuthService` owns the authentication store and `WebhookService` owns the
delivery runtime (spec 374). Webhook-producing writes use `DomainEvent`
(spec 375). The server coordinates persistence. Follow the
[service boundaries](engineering/refactoring-roadmap.md) and check the
[manual retry durability limitation](review-response.md#twelfth-review)
when adding operations that acknowledge a persistent change.

## 12. Further reading

- `docs/contributor-guide.md` - how to make a change.
- `docs/ui-guidelines.md` — alignment, spacing and design constants.
- `docs/testing.md` — test strategy.
- `docs/api-contract.md` — current and decided API.
- `docs/adr/adr-002-architecture-guidelines.md` — guidelines.
- `docs/adr/adr-003-self-hosted-collaborative-api.md` — API decision.
- `docs/adr/adr-004-modularization-decision.md` - modularization decision.
- `docs/adr/adr-007-production-web-server.md` - Axum/Tokio/Tower server decision.
- `docs/adr/adr-008-sessions-and-sqlite.md` - sessions, Argon2id and SQLite decision.
- `docs/adr/adr-009-realtime-transport.md` - WebSocket change feed and staged CRDT.
- `docs/adr/adr-010-webhook-delivery-and-shared-limits.md` - ureq/rustls and SQLite rate limits.
- `docs/adr/adr-011-yrs-crdt-merge.md` - Yrs per-page text CRDT and projection.
- `docs/adr/adr-012-client-yrs-and-awareness.md` - client session and carets.
- `docs/adr/adr-013-remote-websocket-client.md` - remote REST/WebSocket transport.
- `docs/adr/adr-014-server-login-settings-ui.md` - server login/settings page.
- `docs/adr/adr-017-icon-package.md` - Material Symbols icon package decision.
- `docs/adr/adr-023-multi-node-consistency.md` - multi-node coordination foundation.
- `docs/adr/adr-024-authoritative-mutation-and-delivery.md` - atomic document mutation acceptance.
- `docs/adr/adr-025-authoritative-collaborative-generations.md` - persisted authoritative Yrs document generations.


### Desktop session transitions

Departure and workspace-operation coordination live under
[`ui/transition/`](../src/ui/transition/mod.rs): `state.rs` owns intents,
phases and delay timing, `coordinator.rs` owns ownership and transition
rules, `presentation.rs` renders waiting/recovery choices with shared
controls, and `recovery.rs` applies the chosen side effect. State and
coordination have no egui or `IonOfNotesApp` dependency; the architecture suite
guards that boundary (spec-281). Session handles use explicit ownership states
in `desktop_session.rs` (spec-280), and catalog publication runs through one
ordered writer (spec-277).

The [desktop session controller](../src/app/desktop_session.rs) opens the
local profile, prepares remote connections, and handles remembered-session
files. Its local fallback has no catalog write target, preserving unreadable
profile data. The desktop applies the controller's result to the interface.

An acknowledged local workspace switch and a desktop client replacement both
enter the new workspace through the session reset in
[ui/apply/session.rs](../src/ui/apply/session.rs). This clears editor history,
drafts, search filters, cached resource projections and pending collaboration
updates. It also leaves the previous result receivers behind and creates a new
awareness session. Device preferences stay on the desktop. Commands collected
in the previous session stop at the transition boundary.

Desktop video work follows the same ownership boundary. The remote transport
uses a dedicated one-shot worker with a cloned authenticated REST client, so
page navigation and ordinary remote requests can continue during a media
transfer. In-process video requests lease the desktop client through the
workspace operation coordinator. The viewer applies a result only to the
session and page that initiated it. Window close waits through the existing
departure handling while a video request is active.

`Client::download_video` uses the optional `MediaTransport` capability. The
desktop adapter and REST worker implement binary reads separately from JSON
requests, sharing the client error types. The local and streaming server paths
share the video upload lookup and its authorization rules.

[`app/media_staging.rs`](../src/app/media_staging.rs) owns the profile-local
playback file, private permissions and startup sweep. A stage is passed to the
external player only after the initiating desktop session accepts the result.

The video viewer renders a borrowed page-scoped list from the workspace
projection. Video and template dialogs share their centered window and card
components in `ui/widgets/surfaces.rs`.


### Desktop search lifecycle

Search reserves at most one request for the current desktop session. A
successful result is associated with its query and workspace version. When
either changes, the previous results stay hidden and the latest request is
eligible as soon as the worker is free. A failed request remains retryable.


### Feature-owned desktop commands

Search, AI, and server connection commands are defined as distinct enums
under [ui/commands](../src/ui/commands). Each feature handles its enum
exhaustively. The root command retains routing and cross-feature policy, such
as flushing pending edits before a connection command.


### Feature rendering data

The icon picker reads its assets from the active workspace. AI settings
borrow the model catalog, endpoint and response from the assistant state.
The shared frame view does not own either payload.


### Sidebar rendering

The [sidebar layout](../src/ui/render/sidebar.rs) composes navigation,
tabs, customization, and the footer. The sidebar modules own shortcut
interpretation, drag targets, and page-tree interactions.


### Account and settings ownership

The account controller owns profile requests, the current profile, and test
email refresh scheduling. Settings owns the dialog, preferences, and imports.
The desktop handles account deletion by applying its existing disconnect
transition.

The multi-node coordination foundation (ADR-023, specs 401-408) adds explicit
deployment modes, timed workspace revision leases with shared-store reload,
workspace-scoped content storage, a sequenced cluster event bus with resume and
presence expiry, generation-fenced worker leases and cross-node session/access
invalidation. Production shared adapters in `src/cluster/postgres/`
(spec-472) implement all four coordination ports on PostgreSQL schema v16
(shared leases/events/content, durable publication identities with v9 legacy
backfill and v10 retention timestamps, v12-v14 timestamp/trigger/retention
metadata, v15 worker renewal operation identity and v16 durable deferred
ownership cleanup), and
`app::serve` wires them with Redis shared limits for
`multi-node-self-hosted`; an optional shared directory
(`ION_OF_NOTES_SHARED_CONTENT_DIR`) provides filesystem content storage. The
in-process two-node harness and opt-in PostgreSQL adapter tests verify the
contracts; `scripts/powershell/smoke-multi-node.ps1` verifies the deployed two-container
scenario and `scripts/powershell/smoke-rolling-migration.ps1` last recorded cross-version
schema v6→v16 Docker rolling migration (2026-12-27, commit `850af42`; schema
v12-v14 add timestamp defaults/repair, identity trigger and retention index,
v15 adds worker renewal operation identity and v16 adds durable deferred
ownership cleanup), pending-publication recovery and content-size metadata.
See
[multi-node operations](operations/multi-node.md) for configuration,
backup/restore with shared media, failure handling and recorded readiness
gates. The [mixed-edit example](technical-study-guide.md#8-crdt-in-depth-yrsyjs)
shows why a durable revision alone cannot establish CRDT convergence.

[ADR-024](adr/adr-024-authoritative-mutation-and-delivery.md) defines the database
transaction as the cluster document mutation acceptance point. REST and CRDT
operations take an exclusive lease, use synchronous atomic document persistence,
and mirror the resulting durable revision. A later lease holder repairs a
lagging mirror before applying new changes.
[ADR-025](adr/adr-025-authoritative-collaborative-generations.md) adds the
authoritative complete Yrs document state per page to that same atomic cluster
transaction (spec 461); nodes hydrate and replay collaborative edits from the
shared generation so missing-origin replacement and subsequent edits converge.
`src/cluster/mutations.rs` defines the operation identity and durable outcome
shared by the request dispatcher and the document store. A retry can resolve
its transaction without applying the document mutation a second time.

PostgreSQL full-snapshot writes stage desired pages and blocks through COPY
into transaction-local tables and let the database compute changed/removed
rows, preserving unchanged row timestamps and avoiding client transfer of
existing JSON (spec 503); baseline-aware full writes stage shared
copy-on-write block payloads as `NULL` JSON so PostgreSQL reuses their existing
block rows instead of re-serializing every unchanged block (spec 559);
reparsed blocks with equal stored content also reuse the baseline row while
children remain separate row entries (spec 562); scoped page/block writes and
SQLite page/full writes reuse stored row JSON for unchanged blocks through
content comparison and update only location columns for moved blocks, while
genuinely changed/new blocks serialize once (spec 564).
Authoritative CRDT replacement generations append only changed
title/text/structure/property/row operations while retaining old history for
stale-client convergence (spec 504); existing generation documents apply those
updates in place without copying complete history, while a synchronized lazy
seed transitions once to a fresh generation client id (spec 559). When retained
history exceeds the operation budget, a deterministic compact checkpoint
increments the document generation metadata, updates captured page state, and
stale clients receive a `CrdtReset`/detailed-sync full snapshot while stale
generation updates are rejected (spec 563); the desktop reset recovery rebases
offline local block text edits onto the reset snapshot and dispatches them with
the new generation (spec 566). Ownership
expiry is calculated in the SQL ownership write and
validated against post-commit database time; shared `LeaseWindow` helpers keep
workspace and worker validity semantics aligned (specs 505-506, 516). Coherent
cluster projections are reused through lightweight authoritative
revision/marker checks; when revisions change, PostgreSQL and SQLite compare
per-page content markers and load only changed/removed pages (plus
collaboration only when its marker changed), reloading one complete committed
snapshot on any adapter that opts out of markers or returns an inconsistent
delta (specs 511, 559, 561). Ownership compensation uses the shared
bounded cleanup contract in `src/cluster/postgres/ownership.rs`: 50 ms pool
checkout, 10 ms lock and 25 ms statement limits, classified `CleanupOutcome`
results and observable `OwnershipCleanupMetrics` without replacing the primary
operation error (spec 542). Uncertain workspace cleanup is queued by exact
workspace/node/token (max 64, deduplicated) in both a bounded in-process queue
and schema v16 `cluster_deferred_ownership_cleanups`, retried through
`retry_deferred_ownership_cleanups()` and bounded maintenance, and audited via
pending/recovered counters with lease TTL as the final safeguard (specs
543, 556). Publication maintenance discovers eligible workspaces through
deterministic keyset pages guarded by independent row, workspace, batch and
elapsed-time budgets with restartable progress (specs 545-547). The web router
runs bounded `ClusterMaintenance` slices periodically without holding the
shared server mutex, resuming the workspace cursor while work remains (spec
557), and worker lease claim/renew/release runs outside that mutex through
cloned `ClusterWiring` handles (spec 555).
`ClusterWriteContext` carries the active lease token and expected durable
revisions into the accepting PostgreSQL transaction; stale or expired writers
are fenced before any document, CRDT, outcome or publication commit. Workspace
and collaboration reads use repeatable-read snapshots (including the combined
`ClusterSnapshot`), worker generations persist across release, lease/worker
expiry uses post-lock database time with deadline-bounded acquisition, expected
revision rows are locked before validation, publication identities survive
event-history retention within a pending-aware retry horizon, and ordinary
page/block writes carry `ClusterWriteScope` to persist only affected rows
(specs 475-495).

`cluster/publication` owns ordered delivery and acknowledgment of transient
and durable publications. `cluster/consumption` tracks the applied sequence
and calls `cluster/recovery` to retain a pending reset. `server/cluster`
connects these services to authoritative state, collaboration, CRDT and the
local realtime hub (spec-430). `cluster/postgres/` supplies the shared
PostgreSQL revision, worker, event and content adapters (spec-472).
`cluster/failure` gives the consumer and transport adapters a typed failure
with its cause. An invalid event initiates recovery through its sequence.
Storage failures preserve the outstanding event or reset for retry (spec-431).

### Platform capabilities

`src/app/platform.rs` is the shared capability descriptor for desktop and
Android: file dialogs, clipboard image/text, external video player, native
credential store, custom window chrome, keyboard shortcuts, touch input, soft
keyboard and screen reader. Presentation adapters (`src/ui/platform.rs`)
consult the descriptor before invoking native APIs, so an unsupported target
returns an explicit empty/unavailable result instead of attempting a
desktop-only integration. Compile-time target cfg still selects dependency
availability. `tests/android.rs` locks the Desktop/Android capability matrix
and `tests/architecture.rs` guards renderer independence.

The Android NativeActivity target keeps eframe without AccessKit and adds an
independent accessibility bridge instead: `src/ui/accessibility.rs` projects
the active page, sidebar, blocks, status, settings and overlays into an
AccessKit tree, while `src/android.rs` attaches `accesskit_android`'s
`InjectingAdapter` to `IonContentView` (`IonActivity.accessibilityHostView`)
and dispatches queued `ActionRequest`s to the same app commands as touch
(spec 0680). `tests/accessibility.rs` covers tree semantics, action dispatch
and focus order.

### Behavioral boundary enforcement

The UI reaches background remote work through detached-client helpers owned by
the composition root (`DesktopApi::with_remote_client`, `spawn_remote_job`,
`spawn_remote_logout` and password helpers). `src/ui` does not name remote
transport types or call binary endpoints directly; local-only server access
remains explicit for storage readiness and workspace persistence coordination.
The architecture suite guards that source boundary, while renderer submodules
stay independent of the application, client and server types.

| Structural rule | Behavioral guarantee | Regression evidence |
| --- | --- | --- |
| Renderers receive narrow borrowed views | Rendering cannot reach editor, client or server state | `tests/architecture.rs` renderer guards, `tests/ui.rs` |
| UI uses the typed client | Local and remote operations share requests, errors and authorization | `tests/client.rs`, `tests/remote.rs`, `tests/architecture.rs` |
| Operations carry session ownership | A departed session cannot mutate a replacement session | `tests/remote.rs` session-replacement tests, `tests/ui.rs` transitions |
| Server owns upload metadata | Desktop projections reconcile the persisted record | `tests/client.rs`, `tests/media.rs` |
| Backup includes all storage components | Restored media bytes remain accessible after restart | `tests/release.rs`, `scripts/smoke_backup_restore.py` |

### Background result ownership

The desktop replaces the remote command and account result channels when
installing a client. Replacing a connection request also replaces its result
slot before any reply can be applied. Workspace-scoped imports and cover jobs
carry the editor session ID, which changes when a workspace is reopened.
AI provider probes and generated output use replaceable channels bound to
the current provider configuration. Page permission results additionally
check the selected page before publishing.
## Native desktop shell

The Windows and Linux trays deliver OS events through the native tray adapter.
The client maps those events to workspace activation, command search or the
assistant. Floating viewports use the current desktop session and the same
search filters and assistant state as the main window.

The server binary can opt into the native tray feature independently of the
desktop UI. It composes the regular Axum server on a worker thread and uses
the listener's graceful shutdown signal to stop and rebind on restart.

Device enrollment and verification use server/handlers/devices.rs. The e2ee facade re-exports local challenge operations from e2ee/verification.rs.

## Shared confirmation controller (spec 0785)

`ion-model::diff::ConfirmationController` is the single three-way confirmation and conflict path; desktop local and remote confirmation handlers apply its outcome through `IonOfNotesApp::apply_workspace_confirmation`.

## Persistence coordination split (spec 0787)

`src/server/persistence/` separates write admission/barriers (`admission.rs`), background worker queue (`worker.rs`), failure recovery/reload (`recovery.rs`), snapshot helpers and mutation outcomes; `mod.rs` remains the persistence facade and cluster-write coordinator.

## Shared mutation plan (spec 0805)

`ion-model::WorkspaceMutationPlan::between` compares copy-on-write baseline/current workspaces once for changed/removed pages, order and metadata. Server revision advancement and clustered persistence scope resolution consume this plan.
