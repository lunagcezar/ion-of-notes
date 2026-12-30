# Refactoring roadmap

This document records the general refactoring passes and the work that is
deliberately deferred. It complements `docs/architecture.md` and
`docs/review-response.md`.

## 1. Implemented

| Refactor | What changed | Spec |
| -------- | ------------ | ---- |
| Central route policy | One `RoutePolicy` table owns the capability, block-limit kind, owner-only flag and page-scoped flag. `route_capability`, the block-limit calculation and the v2 authorization checks read it. | `spec-078` |
| Shared CRDT text helpers | `src/crdt_text.rs` owns the block-tree walk, text collection and projection used by the server and desktop CRDT sessions. `walk_blocks` / `walk_blocks_mut` live in the model. | `spec-079` |
| Sidebar decomposition | `render_sidebar` is a small shell; customize mode, the default list and the bottom group are separate functions. | `spec-080` |
| Pipeline stages | Version, login throttle, authentication, runtime limits, capability and authorization are separate functions in `server/routes/pipeline.rs`; `handle_v2_inner` is a short `?` sequence plus dispatch. | `spec-082` |
| Transport segregation | `RequestTransport` owns `handle`; `CollabTransport` owns CRDT/realtime/awareness; `WorkspaceApi` is the composite. `Client` request methods need only `RequestTransport`. | `spec-083` |
| Resource-oriented client | `src/client/` is split into pages, sharing, blocks, databases, views, comments, webhooks, collab and the shared request core. | `spec-084` |
| Transport adapter split | `server/web/` is split into router/state, HTTP translation, operations and WebSocket modules; `remote/` is split into session, HTTP, realtime and CRDT modules. | `spec-085` |
| Typed handler errors | V2 resource adapters return HandlerResult and the dispatcher attaches the request ID once. | spec-087 |
| Search state/view | Search fields are grouped into `SearchState` and `SearchView`; references use `self.search.*` / `view.search.*`. | `spec-088` |
| Per-block SQLite persistence | SQLite stores one `workspace_blocks` row per block; single-block edits use `persist_block` and legacy page JSON migrates once. Workspace metadata and collaboration remain JSON documents in their tables. | `spec-133` |
| Read snapshot outside the lock | `ReadView` shares the authorization/projection rules; v1 and heavy v2 GETs project from a version-keyed snapshot and HTTP writes publish it. | `spec-143`, `spec-150`, `spec-151` |
| Normalized block index | `WorkspaceIndex` keeps `block_id -> page_id` with a verified fallback. | `spec-144` |

| Server persistence coordinator | One module owns adapter selection, ordered writes, collaboration saves and durability barriers. | spec-242 |
| Feature-owned commands | Sidebar, search, AI, and server connection commands are grouped by feature. | spec-230 |
| Performance baseline | Workspace, preview, snapshot clone and lock contention measurements are reproducible through the opt-in harnesses. | spec-245 |

## 2. Server request work

| Item | Current state | Follow-up |
| ---- | ------------------ | --------------------- |
| Service split | **Implemented (spec-374):** `AuthService` owns the `AuthStore` (login verification with dummy-hash timing, session creation/resolution/logout, account/email-token store methods) and `WebhookService` owns the webhook runtime (allowlist flag, sender, outbox durability) plus subscription/delivery/requeue/prune/result logic in `server/services/`; `WorkspaceServer` delegates and keeps persistence ordering locks in one place. | Keep the services as the boundary for later multi-node/session work. |
| Cluster event services | **Implemented (spec-430):** `cluster/publication`, `cluster/consumption` and `cluster/recovery` own delivery, acknowledgment and pending resets. `server/cluster` applies the corresponding workspace and realtime effects. | Use the cluster service boundary for typed failure handling. |
| Domain events | **Completed (spec-375):** `DomainEvent` covers page (including moved/properties), database, view, comment, file upload and the shared video media upload (`file_upload.completed`); no direct `emit_webhook` calls remain outside `server/events.rs`, enforced by `tests/architecture.rs`. Block mutations are covered by page `content_updated`; share changes have no dedicated webhook event type in the public contract (spec 375 scope excludes new event types). | Add block/share event types only if the public webhook contract expands. |
| Store ports | `WorkspaceStore` and `CollabStore` still have the same shape and separate null adapters. R21 added atomic mutation outcomes (`SnapshotStore::persist_with_outcome`), bounded idempotency receipts and a cross-adapter conformance suite; `ion-storage` extraction remains deferred by ADR-031 amendment (spec 0710). | Do not collapse or extract adapters until transactional mutation/retention contracts and conformance invariants are stable. |
| Second HTTP adapter | **Completed (spec-378):** the hand-written HTTP/1.1 parser/formatter and `serve_once` were removed; `serve_on`/`serve_forever` hand the listener to the Axum router and all HTTP tests exercise Axum. | - |

## 3. UI and domain

| Item | Current state | Follow-up |
| ---- | ------------------ | --------------------- |
| Composable app state | `SearchState`, `SharingState`, `CollaborationState`, `AiState`, `ServerState` and `SettingsState` are grouped; the remaining flat fields are window/navigation state. | — |
| Narrow view models | **Completed (spec-377):** `ChromeView`, `SidebarView` and `ContentView` are narrow render inputs; sidebar/content submodules (including library/database peek rendering) no longer reference `ViewState`, and `tests/architecture.rs` guards the boundary. | Add fields only when the owning renderer needs them. |
| DTO/domain separation | **Completed (spec-376):** user plus page (`PageDraft`, `PageSummary`, `SearchResult`), database/data source/table row/input, view/filter/sort/query and file/upload/attachment DTOs live in `model/dto/*.rs`; domain modules re-export them so the `model` facade and JSON/API wire shapes are unchanged. `model/database.rs` and `model/file.rs` are now facades; `view.rs` keeps filter/sort evaluation and `page.rs` keeps page behavior. | Add new wire shapes to `model/dto/` from the start. |

## 4. Rules for the next refactor

1. **Keep external behavior unchanged.** Run the full gate and the desktop
   tests after every slice.
2. **One resource family per change.** Do not mix comments, databases and
   views in one commit.
3. **Do not add a trait until there is a second implementation or a test
   seam.** The review explicitly warns against a repository per noun.
4. **Prefer moving code over rewriting it.** The route table, pipeline, CRDT
   helpers and client modules were moved, not redesigned.
5. **Update `docs/architecture.md` and this roadmap** when a deferred item is
   completed.

## 5. Measurement

Track the indicators the review suggested:

- business logic left in HTTP handlers;
- duplicate protocol/response code;
- public mutable server state;
- runtime-unavailable trait methods;
- features that require edits across unrelated modules;
- test time and compile time after each slice.

Do not use file count or line count as the only measure.
