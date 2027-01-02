# Spec index — ion-of-notes

Every feature starts here. Each spec covers one implementation cycle. A batch
runs as many cycles as needed within the same request. This index is the map; the
individual files are the source of truth for their scope and acceptance
criteria.

## 1. Lifecycle

```mermaid
flowchart TD
    IDEA[Request, bug or review finding] --> WRITE[Write spec-NNNN]
    WRITE --> TESTS[Write failing tests]
    TESTS --> RED[Observe red]
    RED --> IMPL[Implement]
    IMPL --> GREEN[Observe green]
    GREEN --> DOCS[Update requirements, data model, ADR, docs]
    DOCS --> SHOT[Compare --screenshot if UI changed]
    SHOT --> CHANGELOG[Add CHANGELOG entry]
    CHANGELOG --> COMMIT[Commit naming the spec]
    COMMIT --> MORE{More requested items?}
    MORE -->|yes| WRITE
    MORE -->|no| DONE[Verify batch and report commits]
    WRITE --> SPLIT{Too large for one spec?}
    SPLIT -->|yes| NEXT[Split into spec-NNNN+1]
    SPLIT -->|no| TESTS
```

Status vocabulary:

| Status | Meaning |
| ------ | ------- |
| **implemented** | Code, tests, docs and changelog are complete and committed |
| **in progress** | This session is actively working on it |
| **plan** | A scoped plan; some phases may still be open |
| **retired** | Kept as history; superseded by a later decision |
| **blocked** | Cannot proceed without a new decision or external input |
| **backlog** | Recorded in `docs/backlog.md`; no spec number assigned until work starts |

Readiness vocabulary (spec-395; use these words in status documents and
reports so a build is not mistaken for a verified runtime):

| Readiness | Meaning |
| --------- | ------- |
| **Designed** | Accepted plan or ADR; no implementation claim |
| **Implemented** | Source code and automated integration tests exist and pass |
| **Build verified** | Compilation, packaging or signing was exercised on a target toolchain |
| **Integration verified** | Automated tests exercise the feature through its public seams |
| **Runtime verified** | The real target runtime or emulator was exercised |
| **Operationally verified** | Deployment, recovery or upgrade was exercised end to end |
| **Deferred** | Deliberately excluded from the present scope |

## 2. Index

| Spec | Title | Status | Notes |
| ---- | ----- | ------ | ----- |
| [0001](spec-0001-project-foundation.md) | Project foundation, documentation, build skeleton | implemented | Rules, docs, Cargo skeleton |
| [0002](spec-0002-domain-model.md) | Workspace domain model, page tree, search | implemented | Tests now live in `tests/model.rs` (spec-008) |
| [0003](spec-0003-workspace-server.md) | Workspace server, API, persistence, loopback | implemented | Core routes and HTTP adapter |
| [0004](spec-0004-client-layer.md) | API client used by the desktop UI | implemented | `Client<A: WorkspaceApi>` |
| [0005](spec-0005-desktop-ui.md) | Desktop window, blocks, table, search, theme | implemented | First UI |
| [0006](spec-0006-screenshot-mode.md) | Screenshot option for visual checks | implemented | `--screenshot` |
| [0007](spec-0007-free-and-open-for-all.md) | Free and open for all | **retired** | Superseded by ADR-003 (accounts, no marketing card) |
| [0008](spec-0008-modular-architecture.md) | Modular architecture, separated tests | implemented | Tests moved to `tests/`, `WorkspaceStore` port |
| [0009](spec-0009-visual-fidelity.md) | Visual fidelity against the reference pictures | implemented | 29 at the time; the set is now 98 plus 72 screenshots |
| [0010](spec-0010-architecture-guidelines.md) | Architecture guidelines and composition root | implemented | `src/app.rs`, ADR-002 |
| [0011](spec-0011-collaborative-server.md) | Self-hosted client/server, decided API | implemented | First slice; `CollabStore` closed in spec-019 |
| [0012](spec-0012-interaction-polish.md) | Frameless window, tabs, shortcuts, Ollama | implemented | `shortcuts.rs`, `ollama.rs` |
| [0013](spec-0013-interaction-polish-and-modularity.md) | Interaction polish, bugs, modularity | implemented | ADR-004, `switcher`, `page_icon` |
| [0014](spec-0014-bug-fixes-and-improvements.md) | Bug fixes and improvements | implemented | Batch of editor/settings/UI fixes |
| [0015](spec-0015-hardening-and-performance.md) | Hardening, missing surfaces, performance | implemented | Settings filter, versions, cache, atomic save |
| [0016](spec-0016-architecture-follow-up-and-observation.md) | Architecture follow-up and clean-room observation | **plan** | A1–A10 done; B1/B2/B4 done; B3 blocked; B5 pending |
| [0017](spec-0017-ui-modularization.md) | UI modularization refactor | implemented | `ui/commands`, `view`, `input`, `apply`, `render/*`, `dialogs/*` |
| [0018](spec-0018-domain-and-infrastructure-modularization.md) | Domain and infrastructure modularization | implemented | `model/*`, `collab/export.rs`, `server/http.rs` |
| [0019](spec-0019-collaboration-persistence.md) | Collaboration persistence | implemented | `CollabStore`, `collab.json` |
| [0020](spec-0020-per-page-writes-and-debounce.md) | Per-page writes and debounce | implemented | `PageDiff`, `CommitPlan`, 250 ms |
| [0021](spec-0021-quality-and-concurrency-baseline.md) | Quality and concurrency baseline | implemented | `ClientError::Encode`, concurrent `--serve`, CI, fmt |
| [0022](spec-0022-workspace-index-and-version-retention.md) | Workspace index and version retention | implemented | `WorkspaceIndex`, 50 versions/page |
| [0023](spec-0023-add-members-sharing-dialog.md) | Add members / sharing dialog | implemented | Functional Share popover |
| [0024](spec-0024-library-views.md) | Library views | implemented | Recents/Favorites/Shared/Private, More menu |
| [0025](spec-0025-settings-pages.md) | Settings pages | implemented (Sidebar page retired 2026-11-12) | General/People/Offline, persisted settings; sidebar layout lives in customize mode |
| [0026](spec-0026-page-actions-and-comments.md) | Page actions and comments | implemented | TOC, discussions, archive, copy contents |
| [0027](spec-0027-onboarding-and-templates.md) | Onboarding and templates | implemented | Purpose modal, starter catalog |
| [0028](spec-0028-i18n-coverage.md) | Internationalization coverage | implemented | en / pt-BR / eo key tables |
| [0029](spec-0029-documentation-and-contributor-guide.md) | Documentation and contributor guide | implemented | Documentation hub and review |
| [0030](spec-0030-api-v2-foundation.md) | API v2 foundation: versioning, errors, capabilities | implemented | `/api/v2`, `ApiError`, capabilities, request IDs |
| [0031](spec-0031-pagination.md) | Cursor pagination and list responses | implemented | `ListResponse`, opaque cursors, client helpers |
| [0032](spec-0032-rich-text-and-blocks.md) | Rich text and the block model | implemented | RichText, metadata, children, block endpoints |
| [0033](spec-0033-page-properties-and-data-sources.md) | Page properties and data sources | implemented | Typed properties, databases, data sources, migration |
| [0034](spec-0034-views-and-database-layouts.md) | Views and database layouts | implemented | View CRUD, filters/sorts, board/calendar grouping |
| [0035](spec-0035-comments-users-and-files.md) | Comments, users and files | implemented | Comment CRUD, users, file uploads |
| [0036](spec-0036-webhooks-and-event-delivery.md) | Webhooks and event delivery | implemented | Subscriptions, signatures, retries, all documented events |
| [0037](spec-0037-limits-and-operations.md) | Limits, rate limiting and operations | implemented | Rate/size/block limits, retry policy, operational errors |
| [0038](spec-0038-axum-web-server-and-contract-suite.md) | Axum web server and contract suite | implemented | Axum/Tokio adapter, B5 contract suite, graceful shutdown |
| [0039](spec-0039-sessions-and-sqlite-storage.md) | Sessions, Argon2id and SQLite storage | implemented | SQLite ports, login/logout/session, JSON migration |
| [0040](spec-0040-realtime-websocket-change-feed.md) | Real-time WebSocket change feed and presence | implemented | WS auth, backlog resume, change broadcast, presence |
| [0041](spec-0041-tls-webhooks-and-shared-limits.md) | TLS webhooks and shared rate limits | implemented | ureq/rustls sender, SQLite rate-limit store |
| [0042](spec-0042-yrs-crdt-merge.md) | Yrs CRDT text merge | implemented | Per-page Yrs text, WebSocket sync/update, projection |
| [0043](spec-0043-client-yrs-and-awareness.md) | Client-side Yrs and awareness | implemented | UI session, in-process CRDT, carets/selections |
| [0044](spec-0044-remote-websocket-client.md) | Remote WebSocket client transport | implemented | ureq REST + background WS, `--server`/`--token` |
| [0045](spec-0045-server-login-settings-ui.md) | Server login and settings UI | implemented | Server URL/email/password, connect/disconnect |
| [0046](spec-0046-module-boundary-refactor.md) | Module boundaries for server, model and command metadata | implemented | Facades, `server/routes`, `server/handlers`, `model/*` |
| [0047](spec-0047-use-case-seam-and-server-state.md) | Use-case seam, capability metadata and server sub-state | implemented | Shared `server/usecases`, `route_capability`, grouped state |
| [0048](spec-0048-build-performance-and-desktop-feature-seam.md) | Build performance and the desktop feature seam | implemented | Default-on `desktop` feature, core/desktop test passes, lean debug info |
| [0049](spec-0049-ui-client-modularization.md) | UI and client modularization | implemented | Command families, settings pages, content split, client retry |
| [0050](spec-0050-server-container-and-compose.md) | Server-only binary and Compose deployment | implemented | `ion-of-notes-server`, Dockerfile, `compose.yml` |
| [0051](spec-0051-container-hardening-and-deployment-operations.md) | Container hardening and deployment operations | implemented | Loopback bind, read-only root, Caddy example, deployment guide |
| [0052](spec-0052-deployment-hardening-ii.md) | Deployment hardening II | implemented | `/ready`, `/metrics`, Docker secret, multi-arch bake, CI container smoke |
| [0053](spec-0053-supply-chain-and-tooling.md) | Supply-chain and tooling baseline | implemented | Pinned toolchain/actions/images, Renovate, `cargo audit` |
| [0054](spec-0054-webhook-reliability.md) | Webhook reliability | implemented | Persistent outbox, worker, dead-letter/requeue, metrics |
| [0055](spec-0055-remote-mode-ux.md) | Remote-mode UX | implemented | Remembered session, background connect, startup restore |
| [0056](spec-0056-production-compose-and-tls.md) | Production Compose and TLS manifest | implemented | Caddy TLS stack, local TLS test, optional backup profile |
| [0057](spec-0057-ui-quality-and-interaction-fidelity.md) | UI quality and interaction fidelity | implemented | Phased layout, editor, icon, sidebar/workspace and settings fixes |
| [0058](spec-0058-multi-workspace-persistence.md) | Multi-workspace persistence | implemented (desktop catalog) | Desktop catalog, JSON migration, switcher, create/rename/delete/switch |
| [0059](spec-0059-app-bar-app-menu-and-sidebar-animation.md) | App bar, app menu and sidebar animation | implemented | Sidebar-width container, notification/compose, sectioned menu, animated sidebar |
| [0060](spec-0060-editor-picker-and-ai-responsiveness.md) | Editor, picker and AI responsiveness | implemented | Release-based drop, virtualized emoji grid, centered icons, async AI |
| [0061](spec-0061-settings-polish-and-number-time-formats.md) | Settings polish and number/time formats | implemented | Close/rail/scrollbar padding, working number and time formats |
| [0062](spec-0062-customizable-sidebar-sections.md) | Customizable sidebar sections and shortcuts | implemented | Row settings/exclude/drag, Add shortcut/section menus, sidebar tabs |
| [0063](spec-0063-sidebar-menus-breadcrumbs-and-gutter.md) | Sidebar menus, breadcrumbs and gutter alignment | implemented | Menu anchoring, breadcrumb padding, gutter centering, idle chevrons |
| [0064](spec-0064-block-editor-drop-targets-and-enter-split.md) | Block editor drop targets and Enter split | implemented | Gap-based drops, Enter creates a block, localized placeholder |
| [0065](spec-0065-page-icon-letter-fallback.md) | Page icon letter fallback | implemented | Empty icon uses the uppercase title letter everywhere |
| [0066](spec-0066-search-and-new-tab-filters.md) | Search and new-tab filters | implemented | Title only, Created by, In, Has comments, show/hide; remove Ask AI |
| [0067](spec-0067-runtime-smoke-tests.md) | Runtime smoke tests | implemented | Real listener, headless binary, Docker Compose smoke |
| [0068](spec-0068-header-icons-and-emoji-rendering.md) | Header, icons and emoji rendering | implemented | Breadcrumb centering, empty-icon fallback, emoji alignment/perf |
| [0069](spec-0069-dialog-sizing-scrolling-and-fixed-close.md) | Dialog sizing, scrolling and fixed close | implemented | Auto-shrink, rail/content scroll, border scrollbar, foreground close |
| [0070](spec-0070-sidebar-tabs-drag-and-remove.md) | Sidebar tabs, drag and remove | implemented | Sidebar tabs, section/shortcut drag, remove actions |
| [0071](spec-0071-popover-positioning-and-inbox.md) | Popover positioning and inbox | implemented | Anchored menus and full-height inbox panel |
| [0072](spec-0072-centralized-ui-metrics.md) | Centralized UI metrics | implemented | Constants-only layout module, even spacing scale, shared sidebar tokens |
| [0073](spec-0073-authentication-boundary.md) | Authentication boundary and security hardening | implemented | v1 auth, no production owner token, login limits, request caps, timeouts |
| [0074](spec-0074-atomic-persistence.md) | Atomic workspace and collaboration persistence | implemented | SnapshotStore port, SQLite transaction, reload after failure |
| [0075](spec-0075-webhook-ssrf-hardening.md) | Webhook SSRF hardening | implemented | Private-host policy and delivery-time DNS guard |
| [0076](spec-0076-principal-authorization.md) | Principal-aware authorization | implemented | Role capabilities, page shares, owner-only routes |
| [0077](spec-0077-review-response.md) | Review response documentation and roadmap | implemented | Security/authorization/persistence/performance docs and finding map |
| [0078](spec-0078-route-policy-table.md) | Central route policy table | implemented | One table for capability, block limit, owner-only and page scope |
| [0079](spec-0079-shared-crdt-helpers.md) | Shared CRDT text helpers | implemented | `crdt_text` module and model block-tree walkers |
| [0080](spec-0080-sidebar-decomposition.md) | Sidebar rendering decomposition | implemented | Sidebar shell plus customize/default/bottom functions |
| [0081](spec-0081-refactoring-roadmap.md) | Refactoring roadmap and implementation notes | implemented | Implemented/deferred refactors and next slices |
| [0082](spec-0082-request-pipeline-stages.md) | Request pipeline stages | implemented | Version/auth/limits/capability/authorization stages |
| [0083](spec-0083-workspace-api-segregation.md) | WorkspaceApi interface segregation | implemented | RequestTransport + CollabTransport |
| [0084](spec-0084-client-resource-modules.md) | Resource-oriented client modules | implemented | Client split by resource |
| [0085](spec-0085-transport-adapter-split.md) | Transport adapter split | implemented | `server/web/` and `remote/` modules |
| [0086](spec-0086-refactoring-round-ii.md) | Refactoring round II | implemented | Status and deferred roadmap |
| [0087](spec-0087-typed-handler-errors-and-comments.md) | Typed handler errors and comments use case | implemented | `HandlerResult`, comments use case, feature-specific handler |
| [0088](spec-0088-search-state-and-view.md) | SearchState and SearchView grouping | implemented | Search runtime/view fields grouped |
| [0089](spec-0089-typed-handlers-remaining.md) | Typed handlers for remaining families | implemented | User/file, blocks, databases, views, webhooks, auth |
| [0090](spec-0090-complete-typed-handlers.md) | Complete typed handler conversion | implemented | CRDT, lists and shared adapters |
| [0091](spec-0091-server-service-modules.md) | Server service modules | implemented | Auth/webhook logic under `server/services/` |
| [0092](spec-0092-sharing-state-and-view.md) | SharingState and SharingView grouping | implemented | Sharing/invite runtime and view fields grouped |
| [0093](spec-0093-collaboration-state.md) | CollaborationState grouping | implemented | CRDT/realtime/awareness runtime fields grouped |
| [0094](spec-0094-ai-and-server-state.md) | AiState and ServerState grouping | implemented | AI and server-login runtime/view fields grouped |
| [0095](spec-0095-settings-state-and-view.md) | SettingsState and SettingsView grouping | implemented | Settings dialog/preference runtime and view fields grouped |
| [0096](spec-0096-narrow-settings-views.md) | Narrow settings view models | implemented | Settings pages receive only their slice |
| [0097](spec-0097-performance-harness.md) | Deterministic performance harness | implemented | Opt-in 1k/10k/50k block timings |
| [0098](spec-0098-sidebar-commands.md) | Group sidebar commands | implemented | `SidebarCmd` behind `Command::Sidebar` |
| [0099](spec-0099-dto-domain-separation.md) | Separate block and comment DTOs | implemented | `model/dto/` owns the v2 shapes |
| [0100](spec-0100-domain-events.md) | Domain events for webhook writes | implemented | `DomainEvent` + `notify` |
| [0101](spec-0101-frame-mutation-gating.md) | Skip idle-frame workspace snapshots and diffs | implemented | Optional undo snapshot + gated commit diff |
| [0102](spec-0102-normalized-emoji-filter.md) | Normalize the emoji query once | implemented | One lowercase pass per catalog scan |
| [0103](spec-0103-cursor-index.md) | Index remote cursors by block | implemented | `O(blocks + cursors)` lookup per page |
| [0104](spec-0104-search-body-reuse.md) | Reuse the search body text | implemented | One body build per page |
| [0105](spec-0105-ui-frame-tracing.md) | Trace the UI frame sections | implemented | `tracing` spans for view/commands/render/commit |
| [0106](spec-0106-shared-expanded-set.md) | Share the expanded page set | implemented | `Arc<HashSet<String>>` in state/view |
| [0107](spec-0107-bounded-awareness-channel.md) | Bound the remote awareness channel | implemented | Capacity 64 with latest-value drop |
| [0108](spec-0108-remote-request-worker.md) | Background remote request worker | implemented | Search/save/replace/CRDT off the UI thread |
| [0109](spec-0109-incremental-search-cache.md) | Incremental search document cache | implemented | Dirty-page re-indexing |
| [0110](spec-0110-block-viewport-culling.md) | Block height cache and viewport culling | implemented | Offscreen blocks/rows skipped after measurement |
| [0111](spec-0111-read-snapshots.md) | Immutable v1 read snapshots | implemented | Workspace/pages reads outside the server mutex |
| [0112](spec-0112-cursor-geometry-cache.md) | Cache remote cursor geometry | implemented | Text-width cache per block/font/index |
| [0113](spec-0113-estimated-block-heights.md) | Estimate uncached block heights | implemented | First-frame far-below blocks skipped |
| [0114](spec-0114-incremental-sqlite-persistence.md) | Incremental SQLite page persistence | implemented | Metadata + one row per page |
| [0115](spec-0115-resource-scoped-authorization.md) | Resource-scoped authorization | implemented | Nested resources, projections, CRDT and WebSocket |
| [0116](spec-0116-operational-hardening.md) | Operational hardening and hot paths | implemented | Proxy trust, fail-closed bind, rate limits, search/UI/SQLite |
| [0117](spec-0117-webhook-outbox-isolation.md) | Webhook outbox outside the workspace lock | implemented | Queue, prepare/send/apply, no I/O under the mutex |
| [0118](spec-0118-query-window-pagination.md) | Query-window pagination | implemented | Index selection and page windows, no full-row clone |
| [0119](spec-0119-block-height-index.md) | Block height index | implemented | Fenwick tree, visible-window rendering |
| [0120](spec-0120-http-auth-seam-and-parser-hardening.md) | HTTP auth seam and parser hardening | implemented | One authentication seam; bounded parsing |
| [0121](spec-0121-single-serving-path.md) | Single serving path | implemented | `serve_on` hands the listener to Axum |
| [0122](spec-0122-offline-awareness-queue.md) | Offline awareness queue | implemented | One-entry pending cursor flushed on reconnect |
| [0123](spec-0123-galley-remote-caret.md) | Galley-based remote caret overlay | implemented | Row-accurate caret and multi-line selection |
| [0124](spec-0124-workspace-sync-observability.md) | Workspace and sync observability | implemented | Pages/blocks/version/sync metrics |
| [0125](spec-0125-workspace-invariant-fuzz.md) | Workspace invariant fuzz | implemented | Deterministic mixed-mutation invariants |
| [0126](spec-0126-lock-contention-harness.md) | Lock-contention harness | implemented | Opt-in 8-thread read/write p50/p95 |
| [0127](spec-0127-windows-session-acl.md) | Windows session-file DACL | implemented | Owner-only ACL before the token write |
| [0128](spec-0128-portable-docs-gate.md) | PowerShell-free docs gate | implemented | Markdown checks in `tests/docs.rs` + `quality.sh` |
| [0129](spec-0129-sqlite-concurrent-instances.md) | SQLite concurrent instances | implemented | Busy timeout + bounded schema retry |
| [0130](spec-0130-release-artifacts.md) | Tagged release artifacts | implemented | Linux server + Windows desktop/server on `v*` |
| [0131](spec-0131-inline-comment-anchors.md) | Inline comment block anchors | implemented | Validated block/text range on comments |
| [0132](spec-0132-async-remote-crud.md) | Asynchronous remote CRUD | implemented | Create/delete/invite/share/version restore on the worker |
| [0133](spec-0133-per-block-persistence.md) | Per-block SQLite persistence | implemented | One block row per edit; page JSON without blocks |
| [0134](spec-0134-crdt-structure-properties-rows.md) | CRDT structure/properties/rows | implemented | Yrs maps for block order, page properties and row cells |
| [0135](spec-0135-desktop-crdt-operations.md) | Desktop CRDT operations | implemented | Session seeds/projects and plans object-map updates |
| [0136](spec-0136-inline-comment-threads.md) | Inline comment threads | implemented | Anchored threads rendered in the page panel |
| [0137](spec-0137-postgres-and-redis.md) | PostgreSQL and Redis adapters | implemented | Optional persistence/auth + shared rate limits |
| [0138](spec-0138-resource-moves-and-uploads.md) | Resource moves and upload ownership | implemented | Destination write checks + durable upload bodies |
| [0139](spec-0139-collaboration-durability.md) | Collaboration durability and resync | implemented | Non-destructive load, durable outbox, reset signal |
| [0140](spec-0140-awareness-ssrf-and-ws-budget.md) | Awareness, SSRF and WS budget | implemented | Session identity, special ranges, message budget |
| [0141](spec-0141-typing-and-overlay-latency.md) | Typing and overlay latency | implemented | Incremental CRDT updates, no background render |
| [0142](spec-0142-actor-identity-and-session-errors.md) | Actor identity and session errors | implemented | Member attribution and 503 on store failure |
| [0143](spec-0143-read-view-outside-lock.md) | Read view outside the workspace lock | implemented | Shared authorization macro + v1 projection after unlock |
| [0144](spec-0144-block-page-index.md) | Block-to-page index | implemented | Derived map with verified fallback |
| [0145](spec-0145-session-cache.md) | Bounded session cache | implemented | TTL + FIFO cap, invalidated on logout |
| [0146](spec-0146-patch-based-undo.md) | Patch-based undo | implemented | Page patches for typing, snapshots for structure |
| [0147](spec-0147-sidebar-virtualization.md) | Viewport-limited sidebar tree | implemented | Flat rows, clip-limited painting |
| [0148](spec-0148-websocket-tickets.md) | Single-use WebSocket tickets | implemented | Header or ticket; query tokens rejected |
| [0149](spec-0149-release-checksums.md) | Release checksums | implemented | `SHA256SUMS` after both platforms |
| [0150](spec-0150-v2-snapshot-reads.md) | V2 reads from an immutable snapshot | implemented | Version-keyed snapshot outside the lock |
| [0151](spec-0151-publish-snapshot-on-write.md) | Publish read snapshots on write | implemented | Arc snapshot published by writes; opt-in and throttled |
| [0152](spec-0152-account-lifecycle.md) | Account registration and passwords | implemented | Invite registration, change and owner reset |
| [0153](spec-0153-browser-ui.md) | Browser UI | implemented | Embedded login/pages/blocks/search app |
| [0154](spec-0154-deepwiki-documentation-review.md) | DeepWiki documentation review | implemented | Adopted findings and reconciled stale claims |
| [0155](spec-0155-third-review-hardening.md) | Third-review hardening | implemented | Invite tokens, proxy trust, TLS, uploads, locks, WS |
| [0156](spec-0156-emoji-picker-warmup.md) | Emoji picker warm-up | implemented | Font-stack opt, progressive glyph warm-up, background restored |
| [0157](spec-0157-block-selection-toolbar.md) | Two-stage select-all and selection toolbar | implemented | Ctrl+A text→blocks, inline/block formats, turn-into menu |
| [0158](spec-0158-rich-inline-toolbar.md) | Rich inline toolbar, comments and reactions | implemented | Color/link/equation, comments, reactions, undo, delete-all |
| [0159](spec-0159-icon-centering.md) | Optical icon centering and invite card | implemented | Ink-bound glyph centering, auto-height invite card |
| [0160](spec-0160-ui-magic-numbers.md) | Centralize remaining UI layout numbers | implemented | Picker/dialog/avatar/toolbar/library/database tokens |
| [0161](spec-0161-sidebar-invite-gap.md) | Sidebar invite card gap and labels | implemented | 8 px switcher gap, non-selectable card text |
| [0162](spec-0162-stable-toolbar-anchor.md) | Stable floating-toolbar anchor | implemented | Anchor follows the text, not the toolbar rect |
| [0163](spec-0163-inline-vs-block-formatting-and-emoji-variants.md) | Inline styles, empty-block Backspace, emoji variants | implemented | Text-only styles, caret hand-off, centered filter, gender/skin tones |
| [0164](spec-0164-material-icon-package.md) | Material Symbols icon package | implemented | Package chrome icons, searchable page catalog, `shape:` migration |
| [0165](spec-0165-subpage-lists-and-trash.md) | Subpage lists, trash and sidebar creation | implemented | Child-page markers, trash/restore, no sidebar New page |
| [0166](spec-0166-library-peek-modes.md) | Library peek modes | implemented | Side default, center/full/new-tab switch, reset on close |
| [0167](spec-0167-library-context-menu.md) | Library context menu and rename | implemented | Favorites/icon/rename/new tab/peek/copy/move/trash, last editor |
| [0168](spec-0168-emoji-categories-and-localization.md) | Emoji categories and localization | implemented | Sections, active bar, recent, CLDR descriptions |
| [0169](spec-0169-custom-emoji-upload.md) | Custom emoji, upload and paste | implemented | Generic assets, SVG rasterization, clipboard, SSRF checks |
| [0170](spec-0170-page-header-comments-and-sidebar-icons.md) | Page header, comments and sidebar icons | implemented | Add icon/cover/comment, comment actions, discussion peek, blank/filled glyph |
| [0171](spec-0171-character-anchored-comments-and-counters.md) | Character-anchored comments and block counters | implemented | Multi-range anchors, per-block counters, floating threads |
| [0172](spec-0172-comment-markers-and-sidebar-crash.md) | Comment markers, Notion details and sidebar crash | implemented | Yellow markers, count header, filled icons, safe sidebar |
| [0173](spec-0173-replies-in-side-peek-and-comment-spacing.md) | Replies in the side peek and comment spacing | implemented | Reply threads, shared composer, toolbar and sidebar fixes |
| [0174](spec-0174-inline-comment-send-from-toolbar.md) | Inline comment send from the floating toolbar | implemented | Target re-publish, visible failure, CRDT regression |
| [0175](spec-0175-local-v2-authentication.md) | Local v2 authentication for comments and blocks | implemented | Tokenless local v2, strict sessions |
| [0176](spec-0176-per-block-comment-lists.md) | Per-block comment lists, hover markers and send icon | implemented | Hover marker, send icon, one multi-block thread |
| [0177](spec-0177-toolbar-and-notion-comment-polish.md) | Toolbar reliability and Notion comment polish | implemented | Toolbar rect, one reaction, emoji grid, borderless composer |
| [0178](spec-0178-shared-emoji-filter-and-comment-chrome.md) | Shared emoji filter, aligned chrome and mention menu | implemented | Shared filter, counter offset, mention popup, icon actions |
| [0179](spec-0179-reaction-chips-and-picker-reuse.md) | Reaction chips, shared picker and comment layout polish | implemented | Aggregated reactions, full picker reuse, alignment, attachments |
| [0180](spec-0180-picker-components-and-reaction-polish.md) | Picker components, implicit add-block and reaction polish | implemented | Tab components, block reactions, local dates |
| [0181](spec-0181-inline-comment-focus-and-picker-parity.md) | Inline comment focus and picker container parity | implemented | Range focus, counter offset, shared picker height, shared chips |
| [0182](spec-0182-comment-persistence-and-frame-cost.md) | Comment persistence, frame cost and shared surfaces | implemented | State API, worker writes, cached projection, interval sweep, shared components |
| [0183](spec-0183-anchor-rebase-block-undo-and-async-persistence.md) | Anchor rebasing, block undo and background local persistence | implemented | TextEdit mapping, focused-block undo, async store worker |

### Recent specs (184-290)

| Spec | Title | Status | Notes |
| ---- | ----- | ------ | ----- |
| [0184](spec-0184-personal-settings.md) | Personal settings | implemented | See `CHANGELOG.md` and the spec |
| [0185](spec-0185-personal-settings-row-alignment.md) | Personal settings row alignment | implemented | See `CHANGELOG.md` and the spec |
| [0186](spec-0186-multilingual-spellcheck.md) | Multilingual spellcheck | implemented | See `CHANGELOG.md` and the spec |
| [0187](spec-0187-localization-formats.md) | Localization formats | implemented | See `CHANGELOG.md` and the spec |
| [0188](spec-0188-calendar-week-start.md) | Calendar week start | implemented | See `CHANGELOG.md` and the spec |
| [0189](spec-0189-mobile-browser-preferences.md) | Mobile browser preferences | implemented | See `CHANGELOG.md` and the spec |
| [0190](spec-0190-browser-push.md) | Browser push while the workspace is closed | implemented | See `CHANGELOG.md` and the spec |
| [0191](spec-0191-weekly-email-digests.md) | Weekly workspace email digest | implemented | See `CHANGELOG.md` and the spec |
| [0192](spec-0192-dictionary-import-dialog.md) | Hunspell dictionary import dialog | implemented | See `CHANGELOG.md` and the spec |
| [0193](spec-0193-page-spelling.md) | Page-wide spelling marks | implemented | See `CHANGELOG.md` and the spec |
| [0194](spec-0194-cross-block-drag.md) | Drag selection across blocks | implemented | See `CHANGELOG.md` and the spec |
| [0195](spec-0195-dictionary-management.md) | Dictionary management | implemented | See `CHANGELOG.md` and the spec |
| [0196](spec-0196-breadcrumb-layout.md) | Compact breadcrumbs | implemented | See `CHANGELOG.md` and the spec |
| [0197](spec-0197-window-close-position.md) | Window controls at the upper-right | implemented | See `CHANGELOG.md` and the spec |
| [0198](spec-0198-window-resize-targets.md) | Resize targets for the custom window frame | implemented | See `CHANGELOG.md` and the spec |
| [0199](spec-0199-block-toolbar-anchor.md) | Floating toolbar for block selections | implemented | See `CHANGELOG.md` and the spec |
| [0200](spec-0200-cross-block-text-selection.md) | Character selection across blocks | implemented | See `CHANGELOG.md` and the spec |
| [0201](spec-0201-selection-toolbar-right.md) | Right-align the floating selection toolbar | implemented | See `CHANGELOG.md` and the spec |
| [0202](spec-0202-page-header-alignment.md) | Page header alignment and Share hover | implemented | See `CHANGELOG.md` and the spec |
| [0203](spec-0203-toolbar-submenu-adjacency.md) | Keep selection submenus next to the toolbar | implemented | See `CHANGELOG.md` and the spec |
| [0204](spec-0204-email-delivery-check.md) | Test delivery of notification email | implemented | See `CHANGELOG.md` and the spec |
| [0205](spec-0205-profile-and-email-settings.md) | Profile photo and email delivery settings | implemented | See `CHANGELOG.md` and the spec |
| [0206](spec-0206-workspace-settings.md) | Workspace settings | implemented | See `CHANGELOG.md` and the spec |
| [0207](spec-0207-workspace-import.md) | Workspace imports | implemented | See `CHANGELOG.md` and the spec |
| [0208](spec-0208-page-update-email.md) | Page update email | implemented | See `CHANGELOG.md` and the spec |
| [0209](spec-0209-workspace-icon.md) | Workspace image icon | implemented | See `CHANGELOG.md` and the spec |
| [0210](spec-0210-desktop-page-navigation.md) | Desktop page navigation and Library controls | implemented | See `CHANGELOG.md` and the spec |
| [0211](spec-0211-page-cover-editor.md) | Page cover editor | implemented | See `CHANGELOG.md` and the spec |
| [0212](spec-0212-desktop-navigation-alignment.md) | Desktop navigation and cover alignment | implemented | See `CHANGELOG.md` and the spec |
| [0213](spec-0213-desktop-control-density.md) | Desktop control density and hover targets | implemented | See `CHANGELOG.md` and the spec |
| [0214](spec-0214-people-management.md) | People management and shared tab styles | implemented | See `CHANGELOG.md` and the spec |
| [0215](spec-0215-desktop-surfaces.md) | Desktop editor and surface corrections | implemented | See `CHANGELOG.md` and the spec |
| [0216](spec-0216-desktop-control-consistency.md) | Desktop control consistency and motion | implemented | See `CHANGELOG.md` and the spec |
| [0217](spec-0217-sidebar-presets-navigation.md) | Sidebar presets and desktop navigation | implemented | See `CHANGELOG.md` and the spec |
| [0218](spec-0218-sidebar-interactions-autoscroll.md) | Sidebar interactions and autoscroll | implemented | See `CHANGELOG.md` and the spec |
| [0219](spec-0219-peek-drafts-and-settings.md) | Center peek, child drafts, and settings controls | implemented | See `CHANGELOG.md` and the spec |
| [0220](spec-0220-shared-local-ai-transport.md) | Shared local AI transport | implemented | See `CHANGELOG.md` and the spec |
| [0221](spec-0221-ai-test-readiness.md) | AI test readiness and response progress | implemented | See `CHANGELOG.md` and the spec |
| [0222](spec-0222-ordered-persistence.md) | Ordered asynchronous persistence | implemented | See `CHANGELOG.md` and the spec |
| [0223](spec-0223-durability-acknowledgments.md) | Durability acknowledgments | implemented | See `CHANGELOG.md` and the spec |
| [0224](spec-0224-workspace-restart-recovery.md) | Recover workspace content at desktop startup | implemented | See `CHANGELOG.md` and the spec |
| [0225](spec-0225-transactional-workspace-transitions.md) | Transactional workspace transitions | implemented | See `CHANGELOG.md` and the spec |
| [0226](spec-0226-desktop-session-isolation.md) | Isolate desktop session state | implemented | See `CHANGELOG.md` and the spec |
| [0227](spec-0227-authentication-form-and-session-storage.md) | Minimize authentication form state and report session file errors | implemented | See `CHANGELOG.md` and the spec |
| [0228](spec-0228-desktop-session-controller.md) | Desktop session controller | implemented | See `CHANGELOG.md` and the spec |
| [0229](spec-0229-search-request-lifecycle.md) | Search request lifecycle | implemented | See `CHANGELOG.md` and the spec |
| [0230](spec-0230-feature-owned-commands.md) | Feature-owned desktop commands | implemented | See `CHANGELOG.md` and the spec |
| [0231](spec-0231-borrowed-render-projections.md) | Borrowed rendering projections | implemented | See `CHANGELOG.md` and the spec |
| [0232](spec-0232-sidebar-rendering-responsibilities.md) | Sidebar rendering responsibilities | implemented | See `CHANGELOG.md` and the spec |
| [0233](spec-0233-settings-account-controllers.md) | Settings and account controllers | implemented | See `CHANGELOG.md` and the spec |
| [0234](spec-0234-design-token-compliance.md) | Design token compliance | implemented | See `CHANGELOG.md` and the spec |
| [0235](spec-0235-button-menu-components.md) | Button and menu components | implemented | See `CHANGELOG.md` and the spec |
| [0236](spec-0236-desktop-surfaces.md) | Shared desktop surfaces | implemented | See `CHANGELOG.md` and the spec |
| [0237](spec-0237-settings-forms.md) | Settings rows and form components | implemented | See `CHANGELOG.md` and the spec |
| [0238](spec-0238-navigation-page-tree-components.md) | Navigation and page tree components | implemented | See `CHANGELOG.md` and the spec |
| [0239](spec-0239-desktop-accessibility-regression.md) | Desktop interaction and accessibility regression | implemented | See `CHANGELOG.md` and the spec |
| [0240](spec-0240-application-error-handling.md) | Report desktop save errors | implemented | See `CHANGELOG.md` and the spec |
| [0241](spec-0241-persistence-and-preview-cost.md) | Bound routine desktop save and preview work | implemented | See `CHANGELOG.md` and the spec |
| [0242](spec-0242-server-persistence-coordinator.md) | Server persistence coordinator | implemented | See `CHANGELOG.md` and the spec |
| [0243](spec-0243-architecture-regression-checks.md) | Architecture regression checks | implemented | See `CHANGELOG.md` and the spec |
| [0244](spec-0244-localized-connection-status.md) | Localized desktop connection status | implemented | See `CHANGELOG.md` and the spec |
| [0245](spec-0245-documentation-performance-baseline.md) | Reconcile the review, architecture and performance baseline | implemented | See `CHANGELOG.md` and the spec |
| [0246](spec-0246-copy-on-write-persistence-snapshots.md) | Share immutable payloads between persistence snapshots | implemented | See `CHANGELOG.md` and the spec |
| [0247](spec-0247-interrupted-workspace-transition.md) | Recover an interrupted workspace transition | implemented | See `CHANGELOG.md` and the spec |
| [0248](spec-0248-acknowledged-desktop-shutdown.md) | Acknowledge desktop saves before closing | implemented | See `CHANGELOG.md` and the spec |
| [0249](spec-0249-desktop-save-recovery.md) | Show local save status and recover failed writes | implemented | See `CHANGELOG.md` and the spec |
| [0250](spec-0250-responsive-persistence-admission.md) | Keep desktop edit admission responsive | implemented | See `CHANGELOG.md` and the spec |
| [0251](spec-0251-asynchronous-member-directory.md) | Load the member directory asynchronously | implemented | See `CHANGELOG.md` and the spec |
| [0252](spec-0252-background-session-ownership.md) | Scope background results to their originating session | implemented | See `CHANGELOG.md` and the spec |
| [0253](spec-0253-desktop-catalog-ownership.md) | Own the local catalog in the desktop session layer | implemented | See `CHANGELOG.md` and the spec |
| [0254](spec-0254-shared-directory-loading-and-retry.md) | Distinguish directory loading, failure and empty results | implemented | See `CHANGELOG.md` and the spec |
| [0255](spec-0255-behavioral-architecture-checks.md) | Enforce editor policy through behavior | implemented | See `CHANGELOG.md` and the spec |
| [0256](spec-0256-shared-control-accessibility.md) | Shared tab and field accessibility contracts | implemented | See `CHANGELOG.md` and the spec |
| [0257](spec-0257-desktop-visual-regression-matrix.md) | Exercise a desktop visual regression matrix | implemented | See `CHANGELOG.md` and the spec |
| [0258](spec-0258-copy-on-write-mutation-benchmarks.md) | Measure copy-on-write mutation and retained memory | implemented | See `CHANGELOG.md` and the spec |
| [0259](spec-0259-cross-session-recovery-regressions.md) | Verify recovery across desktop session boundaries | implemented | See `CHANGELOG.md` and the spec |
| [0260](spec-0260-temporary-workspace-recovery.md) | Explicit temporary workspace recovery | implemented | See `CHANGELOG.md` and the spec |
| [0261](spec-0261-acknowledged-client-replacement.md) | Acknowledge saves before replacing the desktop client | implemented | See `CHANGELOG.md` and the spec |
| [0262](spec-0262-independent-catalog-retry.md) | Retry desktop catalog publication independently | implemented | See `CHANGELOG.md` and the spec |
| [0263](spec-0263-session-owned-save-status.md) | Scope save status to the desktop workspace session | implemented | See `CHANGELOG.md` and the spec |
| [0264](spec-0264-nonblocking-desktop-snapshot.md) | Acknowledge desktop snapshots without blocking the frame | implemented | See `CHANGELOG.md` and the spec |
| [0265](spec-0265-unified-save-transition.md) | Give pending saves one departure coordinator | implemented | See `CHANGELOG.md` and the spec |
| [0266](spec-0266-structural-save-and-close-regressions.md) | Bound close while structural storage is paused | implemented | See `CHANGELOG.md` and the spec |
| [0267](spec-0267-release-editing-history-baseline.md) | Measure editing and history in release builds | implemented | See `CHANGELOG.md` and the spec |
| [0268](spec-0268-incremental-block-snapshots.md) | Share unchanged blocks across page snapshots | implemented | See `CHANGELOG.md` and the spec |
| [0269](spec-0269-lazy-page-history.md) | Defer JSON encoding for page history | implemented | See `CHANGELOG.md` and the spec |
| [0270](spec-0270-collaborative-editing-workload.md) | Measure concurrent collaborative editing | implemented | See `CHANGELOG.md` and the spec |
| [0271](spec-0271-development-component-gallery.md) | Development-only desktop component gallery | implemented | See `CHANGELOG.md` and the spec |
| [0272](spec-0272-desktop-visual-accessibility-matrix.md) | Expand desktop visual and accessibility regression coverage | implemented | See `CHANGELOG.md` and the spec |
| [0273](spec-0273-security-privacy-assurance-register.md) | Register defensive security and privacy evidence | implemented | See `CHANGELOG.md` and the spec |
| [0274](spec-0274-cross-session-release-gate.md) | Require release durability and recovery checks | implemented | See `CHANGELOG.md` and the spec |
| [0275](spec-0275-nonblocking-workspace-import.md) | Import workspace content without blocking desktop frames | implemented | See `CHANGELOG.md` and the spec |
| [0276](spec-0276-nonblocking-catalog-transition.md) | Change local workspaces without blocking desktop frames | implemented | See `CHANGELOG.md` and the spec |
| [0277](spec-0277-asynchronous-catalog-publication.md) | Publish and retry the desktop catalog asynchronously | implemented | See `CHANGELOG.md` and the spec |
| [0278](spec-0278-delayed-workspace-operations.md) | Show delayed workspace operations without releasing storage | implemented | See `CHANGELOG.md` and the spec |
| [0279](spec-0279-worker-stop-recovery.md) | Recover after the workspace operation worker stops | implemented | See `CHANGELOG.md` and the spec |
| [0280](spec-0280-explicit-session-ownership.md) | Give desktop session handles explicit ownership states | implemented | See `CHANGELOG.md` and the spec |
| [0281](spec-0281-transition-coordination-extraction.md) | Extract transition coordination from its presentation | implemented | See `CHANGELOG.md` and the spec |
| [0282](spec-0282-history-encoding-errors.md) | Report history snapshot encoding errors explicitly | implemented | See `CHANGELOG.md` and the spec |
| [0283](spec-0283-import-result-reconciliation.md) | Reconcile acknowledged imports with the local projection | implemented | See `CHANGELOG.md` and the spec |
| [0284](spec-0284-recovery-localization-and-shared-controls.md) | Localize recovery operations and share recovery controls | implemented | See `CHANGELOG.md` and the spec |
| [0285](spec-0285-history-save-path-benchmark.md) | Measure retained history through real persistence adapters | implemented | See `CHANGELOG.md` and the spec |
| [0286](spec-0286-incremental-version-storage.md) | Store SQLite page versions incrementally | implemented | See `CHANGELOG.md` and the spec |
| [0287](spec-0287-websocket-collaboration-benchmark.md) | WebSocket collaboration benchmark | implemented | Two editors, up to 25 subscribers, resume and live allocation observation |
| [0288](spec-0288-platform-release-privacy-tests.md) | Exercise platform-specific session privacy in the release gate | implemented | See `CHANGELOG.md` and the spec |
| [0289](spec-0289-recovery-interaction-visual-matrix.md) | Expand the visual matrix to recovery and interaction flows | implemented | See `CHANGELOG.md` and the spec |
| [0290](spec-0290-review-and-performance-docs-consolidation.md) | Consolidate review history and performance results | implemented | See `CHANGELOG.md` and the spec |
| [0291](spec-0291-immutable-sqlite-history.md) | Immutable SQLite history revisions | implemented | Reject conflicting/duplicate revisions; preserve identical retries |
| [0292](spec-0292-transactional-sqlite-history-reads.md) | Transactional SQLite history reads | implemented | Metadata and history from one read transaction |
| [0293](spec-0293-collaboration-storage-contract.md) | Collaboration storage contract | implemented | Shared immutable history contract across JSON, SQLite and PostgreSQL |
| [0294](spec-0294-history-migration-and-rollback.md) | History migration and rollback | implemented | Preserve legacy history on conflict; verify rollback and reopen |
| [0295](spec-0295-history-save-scaling-benchmark.md) | History save scaling benchmark | implemented | SQLite save latency at four retained history sizes |
| [0296](spec-0296-sqlite-history-deltas.md) | SQLite history deltas | implemented | Apply verified deltas after commit; reconcile other connections |
| [0297](spec-0297-json-sqlite-save-comparison.md) | JSON/SQLite save comparison | implemented | Compare adapters with same retained-history fixture |
| [0298](spec-0298-departure-readiness-contract.md) | Departure readiness contract | implemented | One readiness interface for transitions |
| [0299](spec-0299-desktop-component-contracts.md) | Desktop component contracts | implemented | Layout, interaction, accessibility and localization contracts |
| [0300](spec-0300-desktop-visual-audit.md) | Desktop visual audit | implemented | Matrix audit and localized People role labels |
| [0301](spec-0301-workspace-switcher-identity.md) | Workspace switcher identity | implemented | Displayed workspace name and icon in switcher |
| [0302](spec-0302-desktop-keyboard-navigation.md) | Desktop keyboard navigation | implemented | Sidebar controls first in keyboard traversal; focus/tooltips |
| [0303](spec-0303-nested-page-actions.md) | Nested page actions | implemented | Parent actions stay open across nested submenus |
| [0304](spec-0304-workspace-icon-picker.md) | Workspace icon picker | implemented | Reuse emoji/upload picker for workspace creation/rename |
| [0305](spec-0305-project-agpl-license.md) | Project AGPL license | implemented | GNU AGPL v3 license and packaged releases |
| [0306](spec-0306-bundled-hunspell-dictionaries.md) | Bundled Hunspell dictionaries | implemented | 54 versioned dictionaries with licenses |
| [0307](spec-0307-linux-desktop-build.md) | Linux desktop build | implemented | Native Linux build and dictionary installation documented/verified |
| [0308](spec-0308-block-handle-actions.md) | Block handle actions | implemented | Block actions from drag handle or Ctrl+/ |
| [0309](spec-0309-external-store-container.md) | External store container | implemented | Optional Compose PostgreSQL/Redis configuration |
| [0310](spec-0310-first-run-connection-choice.md) | First-run connection choice | implemented | Local, anonymous or self-hosted first launch |
| [0311](spec-0311-image-blocks.md) | Image blocks | implemented | Drop and resize images in document blocks |
| [0312](spec-0312-image-actions-and-viewer.md) | Image actions and viewer | implemented | Captions, comments, crop, download, zoom and pan |
| [0313](spec-0313-native-image-drop.md) | Native image drop | implemented | Drop without pointer position |
| [0314](spec-0314-desktop-notifications.md) | Desktop notifications | implemented | Editor feedback notifications and retry actions |
| [0315](spec-0315-block-action-menu.md) | Block action menu | implemented | Searchable block actions, colors and full-row highlight |
| [0316](spec-0316-local-link-previews.md) | Local link previews | implemented | Workspace link previews; external addresses only |
| [0317](spec-0317-workspace-logout.md) | Workspace logout | implemented | Return to sign-in and revoke remote sessions in background |
| [0318](spec-0318-image-drop-placement.md) | Image drop placement | implemented | Preview drop boundaries and insertion slot |
| [0319](spec-0319-image-action-menu.md) | Image action menu | implemented | Search actions, discussions, move/delete image blocks |
| [0320](spec-0320-empty-block-range-selection.md) | Empty block range selection | implemented | Highlight empty blocks in drag selection and delete with Backspace |
| [0321](spec-0321-sign-in-popup-flow.md) | Sign-in popup flow | implemented | Sign-in popup after logout and self-hosted choice |
| [0322](spec-0322-deep-review-skill.md) | Deep code review skill | implemented | Standard review report format and skill |
| [0323](spec-0323-gitlab-quality-and-security.md) | Restore the GitLab quality and security jobs | implemented | See `CHANGELOG.md` and the spec |
| [0324](spec-0324-rustsec-dependency-maintenance.md) | Clear the remaining RustSec dependency warnings | implemented | Strict audit and dependency compatibility checks |
| [0325](spec-0325-current-toolchain-app-rename-and-prompt-visual-review.md) | Current Rust toolchain, app rename and prompt visual review | implemented | Rust 1.100.1, `IonOfNotesApp` and documentation cleanup |
| [0326](spec-0326-upstream-yrs-with-audited-advisory-ignore.md) | Return Yrs to crates.io with a tracked advisory exception | implemented | Upstream Yrs, no vendor patch, documented RUSTSEC-2026-0215 ignore |
| [0327](spec-0327-upstream-accesskit-with-tracked-exceptions.md) | Return AccessKit Unix adapter to crates.io with tracked exceptions | implemented | Upstream accesskit_unix, no nexaccess fork/notices |
| [0328](spec-0328-sdd-workflow-skill.md) | Add the project SDD workflow skill | implemented | End-to-end spec, implementation and commit workflow |
| [0329](spec-0329-deliberate-typing-debounce-and-bounded-pending-writes.md) | Bound typing debounce and pending persistence writes | implemented | 1 s idle debounce, 5 s max hold and fresh retry window |
| [0330](spec-0330-restore-spellcheck-with-bundled-dictionaries.md) | Restore spellcheck defaults and packaged dictionary lookup | implemented | Locale bundled default, migration and executable vendor root |
| [0331](spec-0331-alphabetical-spellcheck-dictionary-lists.md) | Sort spellcheck dictionary lists alphabetically | implemented | Bundled catalog and custom entries sorted by display name |
| [0332](spec-0332-consistent-pill-primary-action-buttons.md) | Standardize primary action buttons on pill geometry | implemented | One shared primary pill style and helper |
| [0333](spec-0333-sidebar-settings-column-gap.md) | Add gap between sidebar tab list and preview | implemented | Named settings column gap with preserved inner spacing |
| [0334](spec-0334-dirty-gated-sidebar-actions-and-button-groups.md) | Gate sidebar preset actions on dirty drafts and share button groups | implemented | Dirty-aware Save/Cancel and consistent group gap/height |
| [0335](spec-0335-people-role-dropdown-and-dropdown-sections.md) | Use shared dropdown style for People roles and add dropdown sections | implemented | Muted section captions and optional trailing separators |
| [0336](spec-0336-preset-editor-row-alignment.md) | Align preset name, classification and icon picker in one group row | implemented | Side-by-side preset controls with shared group height |
| [0337](spec-0337-hide-already-added-sidebar-sections.md) | Hide already-added sections from Add section menu | implemented | Active-tab filtering and duplicate guard |
| [0338](spec-0338-translate-sidebar-menu-and-new-terms.md) | Translate sidebar menu and newly surfaced terms | implemented | Missing en/pt-BR/eo keys and localized sidebar menu labels |
| [0339](spec-0339-spelling-marks-inside-text-clip.md) | Keep spelling marks visible inside the text clip | implemented | Underlines painted inside the row bounds |
| [0340](spec-0340-five-second-save-debounce-and-close-flush.md) | Five-second save debounce and immediate close flush | implemented | 5 s quiet period and forced save on close |
| [0341](spec-0341-partially-rounded-action-buttons.md) | Partially rounded action buttons | implemented | Shared 8 px action radius; pill ends remain for tabs |
| [0342](spec-0342-image-limit-five-megabytes.md) | Five-megabyte image limit instead of pixel limit | implemented | 5 MB source cap with post-decode scaling to target side |
| [0343](spec-0343-vertically-aligned-checkbox-rows.md) | Vertically aligned shared checkbox rows | implemented | Shared centered checkbox control across settings and onboarding |
| [0344](spec-0344-detailed-select-options-inside-buttons.md) | Detailed select options inside the shared option button | implemented | Title, description and check mark in one clickable menu row |
| [0345](spec-0345-sidebar-preset-settings-layout-and-shortcut-actions.md) | Sidebar preset settings layout, row buttons and shortcut creation | implemented | Narrow preview, persistent copy header, full-row buttons, compact menu and non-navigating New page shortcut |
| [0346](spec-0346-webp-one-bit-png-and-sanitized-svg-media-pipeline.md) | Standardized media pipeline: WebP, 1-bit PNG and sanitized SVG | implemented | WebP 90% normalization, lossless 1-bit PNG, sanitized SVG and standardized names |
| [0347](spec-0347-generic-email-transport-and-smtp.md) | Generic email transport port and authenticated SMTP delivery | implemented | Transport port, Resend adapter migration, SMTP submission |
| [0348](spec-0348-email-verification-and-password-reset.md) | Email verification and self-service password reset | implemented | Single-use email tokens, anti-enumeration, session revocation |
| [0349](spec-0349-shared-media-validation-and-upload-endpoint.md) | Shared server media validation and authenticated upload endpoint | implemented | Core media rules, 5 MB upload endpoint, quota |
| [0350](spec-0350-browser-app-media-upload.md) | Browser `/app` media upload integration | implemented | DOM upload control using the shared endpoint |
| [0351](spec-0351-video-media-policy-and-validation.md) | Video media policy, validation, naming and storage | implemented | Formats/limit, sniffing, blob reference storage |
| [0352](spec-0352-video-playback-and-transcoding.md) | Video playback, viewer integration and transcoding decision | implemented | ADR-021; range streaming and playback path |
| [0353](spec-0353-web-ui-strategy-and-shared-dom-surface.md) | Web UI strategy: shared DOM client and ADR-020 | implemented | Enforce DOM `/app` over shared contracts, no egui-WASM |
| [0354](spec-0354-invite-message-delivery.md) | Invite message end-to-end or removal | implemented | Wire `MemberDraft.message` delivery safely or remove field |
| [0355](spec-0355-workspace-deletion-danger-zone.md) | Workspace deletion danger-zone flow | implemented | Typed confirmation, local catalog/storage deletion |
| [0356](spec-0356-page-move-to.md) | Real page "Move to" action | implemented | Reparent with destination authorization and cycle checks |
| [0357](spec-0357-placeholder-surface-disposition.md) | Placeholder surface disposition | implemented | Wire real actions, remove dead "soon" entries |
| [0358](spec-0358-custom-workspace-templates-and-search.md) | Custom workspace templates and template search | implemented | Persisted template entity, CRUD, search |
| [0359](spec-0359-filtered-list-pagination-cursors.md) | Filtered list pagination and cursor semantics | implemented | Filtered `has_more`, cursor query binding |
| [0360](spec-0360-local-mode-sharing-flow.md) | Local-mode sharing flow consistency | implemented | Route sharing through client/actor boundary or disable clearly |
| [0361](spec-0361-android-eframe-build-spike.md) | Android build spike with eframe/egui on the NDK | implemented | NativeActivity tablet target, arm64+x86_64 debug APKs verified, emulator smoke pending |
| [0362](spec-0362-os-credential-store-integration.md) | OS credential store integration for remembered sessions | implemented | Platform credential stores with hardened file fallback |
| [0363](spec-0363-webhook-egress-allowlist.md) | Webhook egress allowlist hardening | implemented | Operator allowlist plus existing SSRF rejection |
| [0364](spec-0364-postgresql-and-redis-connection-pools.md) | Connection pooling for PostgreSQL and Redis adapters | implemented | Bounded pools, timeouts, concurrency tests |
| [0365](spec-0365-versioned-schema-migrations-and-adapter-ci.md) | Versioned schema migrations and adapter CI matrix | implemented | SQLite/PostgreSQL migrations, Docker CI services |
| [0366](spec-0366-postgresql-incremental-history.md) | PostgreSQL incremental page history parity | implemented | Normalized version rows, migration, prune |
| [0367](spec-0367-release-readiness-and-backup-rehearsal.md) | Release readiness and backup/restore rehearsal automation | implemented | Preflight checks and executable restore rehearsal |
| [0368](spec-0368-multi-process-crash-recovery.md) | Multi-process crash recovery and concurrent writer suite | implemented | Child-process crash/kill durability tests |
| [0369](spec-0369-scheduled-performance-benchmarks.md) | Scheduled performance benchmarks with artifacts and regression tracking | implemented | Periodic job, JSON artifacts, thresholds |
| [0370](spec-0370-incremental-json-history.md) | Incremental JSON history persistence | implemented | Per-version incremental JSON layout and migration |
| [0371](spec-0371-awareness-deltas-and-coalescing.md) | Awareness deltas and coalesced updates | implemented | Delta protocol and coalesced cursor broadcasts |
| [0372](spec-0372-deep-snapshot-publication.md) | Snapshot publication without deep workspace/collaboration clone | implemented | Measured publication sharing via CoW |
| [0373](spec-0373-per-workspace-write-coordination.md) | Per-workspace write coordination and mutex reduction | implemented | Measured baseline; snapshot reuse and keep-mutex decision |
| [0374](spec-0374-extract-auth-and-webhook-services.md) | Extract AuthService and WebhookService from WorkspaceServer | implemented | Behavior-preserving service extraction |
| [0375](spec-0375-domain-events-remaining-families.md) | Route remaining mutation families through DomainEvent | implemented | Page move/properties and database lifecycle event coverage |
| [0376](spec-0376-dto-domain-separation.md) | DTO/domain separation for page, database, view, file and user | implemented | User DTO family moved to model/dto with stable re-exports |
| [0377](spec-0377-narrow-render-view-models.md) | Narrow renderer view models for sidebar, content and chrome | implemented | Chrome, sidebar and content narrow view structs |
| [0378](spec-0378-remove-legacy-serve-once-parser.md) | Remove the legacy serve_once HTTP/1.1 parser | implemented | `serve_once` removed; Axum serves listeners; parser helpers retained as test support |
| [0379](spec-0379-documentation-status-reconciliation.md) | Documentation status reconciliation | implemented | Fix stale ranges, counts, backlog and statuses |
| [0380](spec-0380-concurrent-sqlite-initialization.md) | Concurrent SQLite initialization | implemented | Bounded WAL setup and cross-process migration coordination |
| [0381](spec-0381-complete-workspace-backup.md) | Complete SQLite workspace backup | implemented | Offline database and upload bundle |
| [0382](spec-0382-application-aware-restore.md) | Application-aware SQLite restore | implemented | Verify schema and workspace records before publication |
| [0383](spec-0383-docker-disaster-recovery.md) | Docker disaster-recovery rehearsal | implemented | Recover independent storage and check authenticated media after restart |
| [0384](spec-0384-credential-migration-recovery.md) | Credential migration and recovery | implemented | Read-only resolution, atomic private updates and observable partial failure |
| [0385](spec-0385-asynchronous-media-operations.md) | Asynchronous desktop media operations | implemented | Background transfers and page/session ownership |
| [0386](spec-0386-typed-binary-media-client.md) | Typed binary media client | implemented | Shared typed read contract for local and HTTP video |
| [0387](spec-0387-authoritative-video-upload-metadata.md) | Authoritative video upload metadata | implemented | Reconcile the persisted server record after upload |
| [0388](spec-0388-private-media-staging.md) | Private temporary media lifecycle | implemented | Profile-private staging and bounded startup cleanup |
| [0389](spec-0389-shared-localized-video-viewer.md) | Shared and localized video viewer | implemented | Borrowed rows, shared floating components and localized media feedback |
| [0390](spec-0390-media-interaction-and-session-transition-tests.md) | Media interaction and session-transition tests | implemented | Remote completion isolation, staging cleanup and localized message regressions |
| [0391](spec-0391-benchmark-comparison-completeness.md) | Benchmark artifact completeness and compatibility | implemented | Structured coverage, compatibility and latency comparison |
| [0392](spec-0392-tail-latency-and-lock-duration-measurements.md) | Tail latency and lock-duration measurements | implemented | Correlated request, wait and hold reports across operation scenarios |
| [0393](spec-0393-behavioral-client-ui-boundaries.md) | Behavioral client and UI boundaries | implemented | Detached remote helpers at the composition root and boundary regressions |
| [0394](spec-0394-contextual-application-errors.md) | Contextual application error reporting | implemented | Backup/restore error phases and categories plus staging phase errors |
| [0395](spec-0395-documentation-consistency.md) | Specification and architecture documentation consistency | implemented | Complete spec index, readiness vocabulary and docs drift regression |
| [0396](spec-0396-android-emulator-smoke.md) | Automated Android emulator launch and smoke test | implemented | Headless emulator smoke script with logcat, screenshot and JSON evidence; runtime pending system image |
| [0397](spec-0397-android-lifecycle-recovery.md) | Android lifecycle and persistence recovery | implemented | Lifecycle flush policy and profile reopen/corruption recovery regressions |
| [0398](spec-0398-platform-capabilities.md) | Platform capabilities and native integration | implemented | Shared capability matrix and capability-guarded native adapters |
| [0399](spec-0399-android-touch-keyboard-accessibility-density.md) | Android touch, keyboard, accessibility and density verification | implemented | Tablet density visual matrix, named accessibility actions and shortcut check |
| [0400](spec-0400-android-release-readiness.md) | Android release readiness matrix | implemented | Level-by-level matrix with honest pending runtime/device gates |
| [0401](spec-0401-supported-deployment-modes.md) | Supported deployment modes and prerequisites | implemented | Local, single-node and multi-node configuration validation and fail-closed startup |
| [0402](spec-0402-authoritative-revision-coordination.md) | Authoritative workspace revision coordination | implemented | Timed workspace leases, monotonic revisions, shared-store reload and concurrent write serialization |
| [0403](spec-0403-shared-content-storage.md) | Shared content-storage adapter | implemented | Workspace-scoped content port with local and shared in-memory adapters |
| [0404](spec-0404-cross-instance-realtime-distribution.md) | Cross-instance realtime distribution | implemented | Sequenced event bus with bounded resume, presence expiry and local hub bridge |
| [0405](spec-0405-persistent-worker-ownership.md) | Persistent worker ownership and recovery | implemented | Expiring generation-fenced worker leases with stale-result fencing |
| [0406](spec-0406-cross-instance-auth-consistency.md) | Cross-instance authorization and session consistency | implemented | Shared session/access reload and auth invalidation events across nodes |
| [0407](spec-0407-two-node-integration-harness.md) | Two-node integration and interruption harness | implemented | HTTP/WebSocket reconnect, shared media and node interruption regressions |
| [0408](spec-0408-multi-node-operations.md) | Multi-node operational documentation and recovery | implemented | Operations/recovery guide with honest pending external runtime/operational gates |
| [0409](spec-0409-container-upload-persistence.md) | Persist uploads under the container data root | implemented | Image/Compose /data root, startup/readiness upload validation and persistence smoke |
| [0410](spec-0410-production-backup-and-compose-rehearsal.md) | Complete production backup profile and Compose recovery rehearsal | implemented | Complete media bundle backup profile and Compose-rendered recovery rehearsal |
| [0411](spec-0411-real-sized-video-upload-limits.md) | Real-sized media upload limits and binary request pipeline | implemented | Binary routes bypass JSON limits with shared 50 MiB video / 5 MB media limits |
| [0412](spec-0412-local-video-playback-session-identity.md) | Safe local video playback session identity | implemented | Unified UUID session IDs, removed playback expect and added fresh local Play regression |
| [0413](spec-0413-cluster-fail-closed-crdt.md) | Fail-closed cluster state, events and CRDT consistency | implemented | Fail-closed shared reload/events, WS CRDT lease, remote CRDT apply and reset Resync |
| [0414](spec-0414-deployment-adapter-validation.md) | Deployment validation tied to actual adapter selection | implemented | Pure backend resolver validates mode, compiled features and conflicting arguments; serve uses only resolved adapters |
| [0415](spec-0415-deterministic-close-flush-test.md) | Deterministic close-flush regression | implemented | Injected store/catalog channels replace wall-clock deadline in the close-flush test |
| [0416](spec-0416-page-scoped-image-assets.md) | Page-scoped image asset authorization | implemented | Assets carry owning page; projections and media GET enforce page read access; legacy assets owner-only |
| [0417](spec-0417-credential-fallback-honesty.md) | Honest credential fallback and temporary sweep | implemented | Write outcomes distinguish native/fallback/disabled; migration only completes on native write; stale temp files swept |
| [0418](spec-0418-async-account-mutations-boundary.md) | Asynchronous remote account mutations and semantic boundary checks | implemented | Background password/reset/registration jobs with session ownership; UI transport generics removed; semantic guard added |
| [0419](spec-0419-environment-aware-benchmarks.md) | Environment-aware benchmark comparison and bytes regression | implemented | Environment approvals, bytes budgets, real-commit baseline and matching-ubuntu-24.04 CI baseline |
| [0420](spec-0420-architecture-documentation-inventory.md) | Architecture and documentation inventory consistency | implemented | Full AGENTS module tree, canonical work status, dynamic ADR range and Android capability parity tests |
| [0421](spec-0421-bundle-publication-hardening.md) | Hardened workspace bundle publication and authenticity boundary | implemented | Synced COMMITTED marker validation, private Unix/Windows permissions and integrity-only docs |
| [0422](spec-0422-ordered-cluster-publication-retry.md) | Ordered cluster publication retry | implemented | Retain the entire unpublished suffix and preserve arrival order |
| [0423](spec-0423-cluster-event-acknowledgment.md) | Acknowledge applied cluster events | implemented | Keep failed effects retryable and preserve the applied prefix |
| [0424](spec-0424-cluster-reset-recovery.md) | Resume interrupted cluster reset recovery | implemented | Retain pending resets until authoritative reload and realtime resync |
| [0425](spec-0425-concurrent-writer-coordination.md) | Coordinate concurrent SQLite writer smoke tests | implemented | Deterministic writer rounds, child diagnostics and crash recovery assertions |
| [0426](spec-0426-bounded-cluster-event-catch-up.md) | Report bounded cluster catch-up progress | implemented | Report applied and observed sequences and require current projections |
| [0427](spec-0427-authoritative-cluster-revision.md) | Make committed document revision authoritative | implemented | Synchronous atomic document acceptance with recoverable revision mirroring |
| [0428](spec-0428-durable-cluster-publication.md) | Persist recoverable cluster publication work | implemented | Store ordered publication records with document changes and drain them after restart |
| [0429](spec-0429-cluster-mutation-reconciliation.md) | Reconcile uncertain cluster mutation outcomes | implemented | Recover accepted keyed writes and deduplicate repeated CRDT updates |
| [0430](spec-0430-cluster-coordination-services.md) | Separate cluster coordination responsibilities | implemented | Dedicated delivery, consumption and reset modules with a server integration |
| [0431](spec-0431-typed-cluster-recovery-failures.md) | Classify cluster failures by recovery action | implemented | Preserve failure causes and recover an invalid event through an explicit resync |
| [0432](spec-0432-incremental-locale-catalogs.md) | Track incremental locale catalogs | implemented | Rebuild embedded translations after a catalog-only edit |
| [0433](spec-0433-native-video-viewer-capture.md) | Capture the native video dialog | implemented | Run the localized desktop visual matrix against a seeded video |
| [0434](spec-0434-android-editor-runtime.md) | Verify the Android editor on an emulator | implemented | OpenGL ES rendering, touch, keyboard, restart and live display changes |
| [0435](spec-0435-document-touch-scrolling.md) | Preserve document scrolling on touch screens | implemented | Keep finger swipes out of mouse-driven cross-block selection |
| [0436](spec-0436-android-network-runtime.md) | Verify Android sign-in and reconnection | implemented | Active bearer for realtime workspace lookup; emulator login and peer edit after server restart |
| [0437](spec-0437-crdt-seed-generation.md) | Fresh CRDT seed generation after resets | implemented | Generation-scoped seed identity and replacement ops converge stale state vectors |
| [0438](spec-0438-cluster-collaboration-writes.md) | Cluster-safe collaboration document writes | implemented | Unified candidate collab transaction, auth-only account deletion and cross-node revocation events |
| [0439](spec-0439-cluster-websocket-authorization.md) | Authorize WebSocket CRDT operations after shared reload | implemented | Lease-protected reload precedes WS CRDT authorization and token sync |
| [0440](spec-0440-pre-auth-upload-buffering.md) | Bound binary upload buffering before authentication | implemented | Pre-body binary upload preflight, single-charge budget reuse and borrowed video validation |
| [0441](spec-0441-local-desktop-backend-choice.md) | Honest local-desktop database backend resolution | implemented | Explicit local backend paths enforced; legacy/default selection preserved |
| [0442](spec-0442-settings-localization.md) | Localize Account and Notifications settings | implemented | All settings copy uses ui_text with en/pt-BR/eo keys and literal guard |
| [0443](spec-0443-eighth-review-ledger.md) | Record the eighth- and ninth-review ledgers | implemented | R8/R9 ledgers, derived docs checks and latest implemented status through 443 |
| [0444](spec-0444-crdt-unicode-offsets.md) | Use UTF-8 byte offsets at Yrs text boundaries | implemented | Reseed and desktop edits convert character offsets to UTF-8 bytes with Unicode convergence tests |
| [0445](spec-0445-cluster-change-replay-order.md) | Order cluster Change and CrdtUpdate replay | implemented | Exact generation replacement updates in Change events and separate lazy/generation client ids |
| [0446](spec-0446-websocket-crdt-capability.md) | Gate WebSocket CRDT updates by capability | implemented | UpdateContent/ReadContent gates before WebSocket CRDT page access with Guest/Member regressions |
| [0447](spec-0447-cluster-background-writers.md) | Coordinate background collaboration writers across nodes | implemented | Workspace-guarded background writes, fenced digest/push workers and auth cleanup ordering |
| [0448](spec-0448-settings-switch-accessibility.md) | Localize Settings switch accessibility labels | implemented | Localized switch WidgetInfo labels and single-boundary setting_row copy |
| [0449](spec-0449-tenth-review-ledger.md) | Record the tenth-review ledger and current status | implemented | R10 ledger, latest status through 449 and derived docs checks |
| [0450](spec-0450-remote-missing-reseed-fallback.md) | Preserve peer history when a remote change has no reseed update | implemented | Local history-preserving fallback for remote pages without carried reseed updates |
| [0451](spec-0451-deterministic-cluster-reset-reseed.md) | Deterministic independent cluster reset reseeds | implemented | Sorted map deletes, history-fingerprinted generation ids and two-node reset convergence tests |
| [0452](spec-0452-websocket-capability-refresh.md) | Refresh WebSocket capabilities after role changes | implemented | Existing sockets refresh connections before dispatch/visibility with demotion regression |
| [0453](spec-0453-webhook-retry-nested-lease.md) | Avoid nested workspace lease on webhook retry endpoint | implemented | Route uses local retry under request lease with clustered HTTP persistence regression |
| [0454](spec-0454-orphan-auth-account-recovery.md) | Recover from auth deletion failure during membership removal | implemented | Invite/register reconcile orphan auth accounts with old-session cleanup |
| [0455](spec-0455-eleventh-review-ledger.md) | Record the eleventh-review ledger and current status | implemented | R11 ledger, latest status through 455 and derived docs checks |
| [0456](spec-0456-documentation-audit.md) | Documentation audit and review traceability | implemented | Reconcile guides and R8/R12 findings without changing runtime behavior |
| [0457](spec-0457-batch-delivery.md) | Batch delivery | implemented | One verified local commit per fix or feature, then continue |
| [0458](spec-0458-foundation-skills.md) | Portable Rust project foundations | implemented | Reusable skills, phase A |
| [0459](spec-0459-product-skills.md) | Product, clean-room, UI and game workflows | implemented | Reusable skills, phase B |
| [0460](spec-0460-assurance-skills.md) | Performance and release assurance | implemented | Reusable skills, phase C |
| [0461](spec-0461-authoritative-collaborative-generations.md) | Authoritative collaborative document generations | implemented | Shared persisted Yrs document state with atomic cluster commits; ADR-025 and missing-origin replay/persistence regressions |
| [0462](spec-0462-webhook-retry-persistence-outcomes.md) | Report webhook retry persistence outcomes | implemented | Typed retry outcome, explicit 503 failure/unconfirmed responses and durable acknowledgment reconciliation |
| [0463](spec-0463-recoverable-membership-accounts.md) | Recoverable membership and account reassignment | implemented | Durable MembershipRecovery records, idempotent cross-store reconciliation and restart regressions |
| [0464](spec-0464-immutable-account-and-departure.md) | Immutable account submissions and departure ownership | implemented | Submitted password owns reconnect, busy controls are disabled, sensitive drafts clear and close waits for pending account operations |
| [0465](spec-0465-bounded-video-range-reads.md) | Bounded video range reads outside the server lock | implemented | Immutable authorized media descriptor, bounded ContentStore range reads and byte-count/lock-release fixture |
| [0466](spec-0466-recovery-outcomes-and-generation-benchmarks.md) | Recovery outcomes, metrics and generation benchmarks | implemented | Typed ReseedOutcome decisions, Prometheus recovery metrics and measured CRDT generation matrix |
| [0467](spec-0467-review-ledger-and-operational-reassessment.md) | Review ledger completeness and operational reassessment | implemented | Distinct historical IDs, dedicated spec columns, automated ledger checks and R8-10/R8-12 reassessment |
| [0468](spec-0468-account-operation-controller-and-settings-localization.md) | Account operation controller and pending-state localization | implemented | Single lifecycle controller with narrow view, accessible pending status and localized server settings |
| [0469](spec-0469-media-range-benchmark.md) | Media range seeking, allocation and contention measurements | implemented | Opt-in 50 MiB range matrix with byte-count assertions and recorded measurements |
| [0470](spec-0470-independent-multi-node-verification-plan.md) | Independent multi-node operational verification plan | implemented | Prerequisites, scenario matrix, evidence and honest pending readiness gates |
| [0471](spec-0471-external-smoke-and-operational-verification.md) | External-image command override and operational smoke verification | implemented | External compose/smoke command override plus recorded PostgreSQL/Redis, Docker recovery and Android emulator evidence |
| [0472](spec-0472-production-shared-cluster-adapters.md) | Production shared PostgreSQL adapters and multi-node wiring | implemented | PostgreSQL schema v6 shared leases/workers/events/content adapters, startup wiring/readiness, pool timeout/validation and async handler store boundary |
| [0473](spec-0473-independent-multi-node-container-rehearsal.md) | Independent multi-node container rehearsal and readiness evidence | implemented | `scripts/powershell/smoke-multi-node.ps1` passes startup validation, cross-node auth/pages/CRDT/media, backup/restore, outages and rolling replacement |
| [0474](spec-0474-rolling-migration-rehearsal.md) | Backward-compatible schema v7 and N→N+1 rolling migration rehearsal | implemented | v7 content size trigger/fallback, PostgreSQL compatibility test and mixed-version v6→v7 container rehearsal |
| [0475](spec-0475-durable-postgres-write-fencing.md) | Durable PostgreSQL workspace write fencing | implemented | Lease token and expected revisions validated inside accepting transaction; stale writers rejected and concurrency regressions pass |
| [0476](spec-0476-consistent-postgres-snapshots.md) | Consistent PostgreSQL snapshots | implemented | Repeatable-read workspace/collab reads and combined `ClusterSnapshot`; blocked-reader test proves one committed state |
| [0477](spec-0477-worker-generations.md) | Preserve worker ownership generations | implemented | Released rows retain generations; delayed release/renew cannot affect newer ownership |
| [0478](spec-0478-lease-deadlines-and-database-time.md) | Bounded lease deadlines and database time | implemented | Pooled checkout/advisory-lock deadline enforcement and PostgreSQL clock expiry checks |
| [0479](spec-0479-concurrent-cluster-initialization.md) | Concurrent-safe cluster initialization | implemented | Advisory-locked transactional snapshot initialization converges concurrent starters on one identity |
| [0480](spec-0480-subscription-reset-semantics.md) | Explicit cluster subscription resets | implemented | Typed `ClusterSubscriptionEvent::ResetRequired` on retained-history gaps |
| [0481](spec-0481-durable-publication-identities.md) | Durable publication identities | implemented | Schema v8 identity table deduplicates publication retries after event retention eviction |
| [0482](spec-0482-required-external-integration-gates.md) | Required external integration gates | implemented | Explicit skip or failure when REQUIRE flags lack PostgreSQL/Redis configuration; CI/smoke wiring guarded |
| [0483](spec-0483-incremental-postgres-pages.md) | Incremental PostgreSQL page and block writes | implemented | Only changed page/block rows upserted or deleted; unchanged timestamps verified |
| [0484](spec-0484-distributed-correctness-skill-and-ledger.md) | Distributed correctness skill, study guide and thirteenth-review ledger | implemented | New portable skill, deep-review rule, study-guide chapter and complete R13 ledger |
| [0485](spec-0485-legacy-publication-identity-recovery.md) | Recover legacy and mixed-version PostgreSQL publication identities | implemented | Schema v9 backfill + runtime discovery; server request recovery and evicted-event policy tests |
| [0486](spec-0486-coherent-startup-snapshots.md) | Coherent startup snapshots during active PostgreSQL mutations | implemented | Two-phase seed lock + fresh repeatable-read startup read; blocked-writer active-mutation test |
| [0487](spec-0487-atomic-same-lease-revisions.md) | Serialize expected-revision checks within one PostgreSQL lease | implemented | Workspace/collab revision rows locked in order; conflicting workspace and collaboration-only writes reject the loser |
| [0488](spec-0488-lease-expiry-after-lock.md) | Evaluate workspace lease expiry after row-lock waits | implemented | Post-lock database time used for expiry; held-row contention returns a usable lease |
| [0489](spec-0489-worker-expiry-after-lock.md) | Evaluate PostgreSQL worker ownership times after row-lock waits | implemented | Claim/renew lock row then read DB clock; blocked renewal returns None and claim returns valid fresh lease |
| [0490](spec-0490-acquisition-deadline-bounds.md) | Bound all PostgreSQL lease acquisition stages by caller deadline | implemented | Deadline-aware pool factory, transaction lock/statement timeouts mapped to TimedOut, bounded cleanup; row-lock timeout test |
| [0491](spec-0491-deterministic-remote-departure-clock.md) | Deterministic remote departure clock and pending-reason diagnostics | implemented | Explicit test clock, near/past-deadline and repeated close/disconnect tests, DeparturePendingReason diagnostics |
| [0492](spec-0492-deterministic-subscription-reset-tests.md) | Deterministic PostgreSQL subscription reset tests | implemented | Explicit-cursor subscribe_from, gapped reset/resume and current-cursor no-reset tests; shared adapter reset regression made race-free |
| [0493](spec-0493-scoped-postgres-cluster-writes.md) | Scoped PostgreSQL cluster persistence for ordinary page/block edits | implemented | ClusterWriteScope page/block paths update only affected rows; timestamp-preservation test |
| [0494](spec-0494-publication-identity-retention.md) | Bounded publication identity retention and pending protection | implemented | Schema v10 timestamps, pending-aware PostgreSQL pruning, in-memory time/count bounds, ADR-026 |
| [0495](spec-0495-postgres-amplification-benchmarks.md) | PostgreSQL write/read/allocation amplification benchmark matrix | implemented | Opt-in matrix with WAL, heap, scans, rows, allocation and latency; small/typical/large results recorded |
| [0496](spec-0496-rolling-migration-labels-and-publication-recovery.md) | Dynamic rolling-migration labels and pending-publication rehearsal | implemented | Source-derived schema labels/artifacts, legacy and late publication recovery scenarios through HTTP, deployment guards |
| [0497](spec-0497-distributed-skill-fourteenth-lessons.md) | Extend distributed-correctness and review skills with fourteenth lessons | implemented | Combined-guarantee, blocking-time, migration and deterministic-test guidance; skill checker passes |
| [0498](spec-0498-fourteenth-review-ledger-and-docs.md) | Fourteenth-review ledger, documentation reconciliation and evidence labels | implemented | R14-01..R14-12 ledger with spec links, schema v10/benchmark/retention docs, automated docs checks |
| [0499](spec-0499-structural-page-diff-persistence.md) | Structural page-diff persistence for PostgreSQL cluster writes | implemented | COW WorkspaceChanges, server durable baseline, Pages scope with removals; model, store, HTTP server and benchmark tests |
| [0500](spec-0500-postgres-persistence-followups.md) | PostgreSQL persistence follow-ups: history hashing, identity sweep, interleaving fixtures and adapter modules | implemented | Schema v11 snapshot SHA-256 caching, proactive retention sweep, shared DB lock fixture, CRDT hydration benchmark, store/cluster module split |
| [0501](spec-0501-blocked-write-rolling-rehearsal.md) | Rolling replacement with an actively blocked old-schema write | implemented | Backed row-lock blocker + concurrent PATCH job, replace node, rollback/title assertion, deployment guard |
| [0502](spec-0502-postgres-followup-verification.md) | PostgreSQL follow-up verification, benchmark closure and documentation reconciliation | implemented | Final benchmark/rehearsal evidence, schema v11/module-map/ledger reconciliation, docs guards |
| [0503](spec-0503-postgres-bulk-snapshot-staging.md) | PostgreSQL bulk snapshot staging and byte-compatible block projections | implemented | COPY staging + server-side row diff, borrowed block JSON projection, batched block upserts, benchmark fixture construction fix |
| [0504](spec-0504-crdt-delta-replacement.md) | CRDT authoritative replacement delta encoding and corrected benchmark fixture | implemented | Delta-only title/text/structure/property/row replacement, bounded state growth regression, corrected CRDT matrix dimensions/numbers |
| [0505](spec-0505-usable-workspace-lease-lifetime.md) | Usable workspace lease lifetime after delayed ownership writes | implemented | Expiry computed in INSERT/UPDATE, post-commit lifetime validation with cleanup/retry, delayed insert/update/deadline/token tests |
| [0506](spec-0506-usable-worker-ownership.md) | Usable worker ownership after delayed claim or renewal writes | implemented | Execution-time expiry in claim INSERT/UPDATE, renewal expiry guard, post-commit validation, delayed claim/takeover/renewal tests |
| [0507](spec-0507-publication-identity-timestamps.md) | Compatible publication identity timestamps and zero repair | implemented | Schema v12 execution-time default/zero repair, old-writer insert retention regression, pending protection |
| [0508](spec-0508-late-legacy-publication-identity.md) | Preserve late legacy publication identities across event eviction | implemented | Schema v13 event-insert trigger registering identities, pending sequence survives eviction, legacy migration tests updated |
| [0509](spec-0509-event-cursor-ahead-recovery.md) | Explicit recovery for event cursors ahead of authoritative history | implemented | Ahead-cursor reset in PostgreSQL/in-memory resume, subscription reset+delivery, Ahead progress classification |
| [0510](spec-0510-clustered-request-benchmark.md) | Complete clustered request-path benchmark matrix | implemented | Opt-in REST sequential/alternating/read and CRDT request latency/allocation matrix with baseline evidence |
| [0511](spec-0511-revision-aware-projection-reuse.md) | Revision-aware coherent cluster projection reuse | implemented | Lightweight revision/markers, cached coherent projection reuse across requests/reads/events/writes, snapshot-load accounting and benchmark improvement |
| [0512](spec-0512-retention-index-batched-cleanup.md) | Retention-oriented publication identity index and batched cleanup | implemented | Schema v14 composite retention index, batched pending-safe prune loop, 1,500-row cleanup/plan regression |
| [0513](spec-0513-copy-staging-tradeoff.md) | Investigate PostgreSQL COPY staging allocation/duration trade-off | implemented | Stage/upsert/delete timing breakdown, dominant block serialization+COPY finding, keep allocation improvement and future binary/cached serialization direction |
| [0514](spec-0514-crdt-long-lived-workloads.md) | CRDT long-lived workload measurements | implemented | Repeated edit/replace, returning-client, four-client, nested/property and deleted-history benchmark with convergence assertions |
| [0515](spec-0515-subscription-init-error.md) | Explicit subscription initialization failure propagation | implemented | Propagate latest_seq lookup failure from subscribe, recovery regression after table restore |
| [0516](spec-0516-shared-ownership-contract.md) | Shared PostgreSQL ownership-window validity contract | implemented | LeaseWindow/validate_returned_ownership shared by workspace/worker lease checks, module map updated |
| [0517](spec-0517-serialization-equivalence.md) | Exhaustive borrowed storage serialization equivalence coverage | implemented | All block kinds/optional fields/rich text/image/color/reaction JSON byte-comparison with model serialization and reload round-trip |
| [0518](spec-0518-mixed-version-publication-rehearsal.md) | Mixed-version interrupted publication retention rehearsal | implemented | Independent connections: old-writer interrupted pending publication, trigger identity eviction survival, retry/restart original sequence |
| [0519](spec-0519-contention-deadline-matrix.md) | Controlled contention and delayed-write regression matrix | implemented | Timed-out workspace acquisition preserves released/active rows and token; consolidated delayed ownership/retention regression matrix |
| [0520](spec-0520-fifteenth-review-ledger-and-docs.md) | Fifteenth-review ledger, stable current open findings and schema v14 documentation | implemented | R15 ledger/current open findings anchor, schema v14 docs, benchmark reconciliation, migration repair test update |
| [0521](spec-0521-skills-fifteenth-lessons.md) | Extend correctness, performance and review skills with fifteenth lessons | implemented | Ownership-final-write, old-writer default/trigger, mixed-version retention, both-direction cursor, measurement-level and fixture-validation references |
| [0522](spec-0522-study-guide-fifteenth-lessons.md) | Technical study guide chapter on ownership timing, schema defaults and end-to-end measurement | implemented | Fifteenth-review teaching chapter and file map pointers |
| [0523](spec-0523-compatibility-and-verification-windows.md) | Mixed-version compatibility windows and verification boundaries | implemented | Explicit v8/v9/v14 writer compatibility, restart refusal, recorded rehearsal schema vs integration scope in ADR-026/deployment/multi-node |
| [0524](spec-0524-coherent-projection-snapshot.md) | Coherent projection snapshot and revision capture | implemented | PostgreSQL/SQLite same-transaction snapshot+markers, write-returned revisions, stale-projection overwrite regression |
| [0525](spec-0525-advance-collaboration-generation.md) | Advance authoritative collaboration generation | implemented | Server monotonic bump on persisted mutations; PostgreSQL rejects divergent same-version collaboration writes; stale-node and same-version regressions |
| [0526](spec-0526-candidate-collaboration-persistence.md) | Candidate collaboration persistence and rejected-mutation isolation | implemented | Sharing/invitation/auth/webhook/outbox candidates commit only after durable success; failed mutation isolation regression |
| [0527](spec-0527-mandatory-projection-recovery.md) | Projection invalidation and mandatory recovery | implemented | Failed/uncertain persistence clears cache and requires coherent reload or fails closed; unavailable-recovery and uncertain-commit regressions |
| [0528](spec-0528-cross-path-recovery-regression-matrix.md) | Cross-path failure, unrelated-write and restart regression matrix | implemented | Membership/sharing/account/comment/workspace/CRDT rejected-mutation matrix and real PostgreSQL cross-node/restart matrix |
| [0529](spec-0529-bounded-on-publish-identity-cleanup.md) | Bounded on-publish publication identity cleanup | implemented | Shared pending-aware LIMIT delete helper; ordinary publish deletes at most 64 expired identities; 3,500-row backlog regression |
| [0530](spec-0530-independent-maintenance-prune-batches.md) | Independently committed maintenance prune batches with admin budget | implemented | Per-batch transaction commit, per-workspace/all-workspace budgets, pending protection, row-lock independent-commit regression |
| [0531](spec-0531-deadline-bounded-post-commit-validation.md) | Deadline-bounded post-commit ownership validation | implemented | Bounded post-commit clock transaction, elapsed deadline checks, workspace/worker cleanup, delayed-validation regressions |
| [0532](spec-0532-clustered-workload-separation.md) | Separate warm, cold, peer-invalidated and recovery clustered workloads | implemented | BenchmarkStore failure/load counters; distinct workload sections and load counts for warm/cold/peer-invalidated/recovery |
| [0533](spec-0533-clustered-crdt-incremental-vs-full.md) | Separate incremental and full-state clustered CRDT workloads | implemented | Previous-state-vector incremental updates vs explicit full-state updates with payload-size assertion and separate metrics |
| [0534](spec-0534-clustered-benchmark-correctness-assertions.md) | Fixture, mutation, final-content and snapshot-count benchmark assertions | implemented | Exact page/block cardinality, committed title/final CRDT text assertions, warm/cold/peer/recovery projection-load count checks |
| [0535](spec-0535-meaningful-benchmark-samples-and-p95.md) | Meaningful clustered benchmark samples and nearest-rank p95 | implemented | >=20 samples per workload, nearest-rank percentile helper and regression, sample-count enforcement in printed metrics |
| [0536](spec-0536-skills-projection-failure-benchmark-lessons.md) | Sixteenth-review lessons in reusable skills | implemented | Distributed/performance/deep-review skills updated for projection provenance, failed-operation isolation, deadline checks and benchmark-equivalence rules |
| [0537](spec-0537-study-guide-sixteenth-review.md) | Sixteenth-review study guide chapter | implemented | Chapter 19 lessons and file-map pointers for coherent projections, recovery isolation, bounded cleanup, deadlines and equivalent benchmarks |
| [0538](spec-0538-sixteenth-review-ledger-and-operational-evidence.md) | Sixteenth-review ledger, current open findings and schema 6→14 operational evidence | implemented | R16 ledger/current findings, schema 6→14 Docker rehearsal evidence on 2026-12-27 at df73755, reconciled docs and docs completeness test |
| [0539](spec-0539-worker-renewal-operation-identity.md) | Worker renewal operation identity | implemented | JobLease renewal_revision, schema v15 column, renewal increment/return, cleanup/release exact identity, digest renewal retention and PostgreSQL regression |
| [0540](spec-0540-conditional-worker-cleanup.md) | Conditional worker cleanup preserving newer renewals | implemented | Full-identity cleanup predicate; delayed revision-1 timeout preserves committed revision-2 renewal regression |
| [0541](spec-0541-overlapping-renewal-and-release-matrix.md) | Overlapping renewal, delayed release and reassignment matrix | implemented | In-memory and PostgreSQL matrix for successive renewals, equal expiration timestamps, stale release and post-reassignment delayed cleanup |
| [0542](spec-0542-shared-bounded-ownership-cleanup.md) | Shared bounded ownership cleanup contract | implemented | CleanupOutcome/metrics, 50ms pool/10ms lock/25ms statement budget, bounded workspace/worker cleanup/release, row-lock contention regression |
| [0543](spec-0543-workspace-cleanup-uncertainty-recovery.md) | Workspace cleanup uncertainty and deferred recovery | implemented | Bounded token-specific deferred cleanup queue, public retry method, cleanup metrics pending/recovered, lock-held acquisition uncertainty regression |
| [0544](spec-0544-post-commit-contention-matrix.md) | Real PostgreSQL post-commit contention matrix | implemented | Delayed validation + row-lock matrix for bounded worker cleanup, deferred metrics and natural TTL takeover |
| [0545](spec-0545-paginated-maintenance-discovery.md) | Paginated publication-maintenance workspace discovery | implemented | Eligible-workspace keyset pagination, progress cursor/has_more, bounded page lookahead, fresh/pending exclusion and resumable-budget regression |
| [0546](spec-0546-independent-maintenance-budgets.md) | Independent maintenance workspace, row, batch and time budgets | implemented | PublicationMaintenanceBudget limits/deadline, budgeted all-workspace and per-workspace maintenance, deadline transaction timeouts and independent-budget regression |
| [0547](spec-0547-maintenance-fairness-and-restartable-progress.md) | Maintenance fairness, restartable progress and startup contention | implemented | Cursor-resumable budgeted maintenance, discovery deadline transaction, fresh/pending/backlog/startup-contention regression |
| [0548](spec-0548-separate-deadline-cleanup-tests.md) | Separate deadline rejection, completion and cleanup tests | implemented | Dedicated late-rejection/cleanup/contention observability regression and computed delay+cleanup elapsed bounds |
| [0549](spec-0549-failed-gate-diagnostics-and-committed-whitespace.md) | Retain failed-gate diagnostics and check committed whitespace | implemented | Per-pass gate logs, failure diagnostics, committed-range `git diff --check`, CI/quality wiring and docs tests |
| [0550](spec-0550-modularize-postgres-integration-tests.md) | Modularize the PostgreSQL integration test suite | implemented | `tests/multi_node_postgres/` directory target split into support/coordination/persistence/migrations/retention/ownership modules with all 47 tests preserved |
| [0551](spec-0551-measure-server-lock-during-worker-coordination.md) | Measure server lock duration during worker coordination | implemented | Opt-in `worker_lock` PostgreSQL benchmark for healthy/contended claim/renew/release server-mutex hold and waiter block; results recorded in performance roadmap |
| [0552](spec-0552-document-compensation-identity-and-ownership-uncertainty.md) | Document compensation identity and ownership uncertainty | implemented | Schema v15 renewal identity, bounded cleanup outcomes/metrics, deferred cleanup recovery, maintenance budgets and residual verification boundaries documented in owning docs |
| [0553](spec-0553-skills-cleanup-lessons.md) | Record cleanup, identity and test-gate lessons in project skills | implemented | Distributed-correctness lessons Q-S and reference checklists for renewal identity, bounded/deferred cleanup, maintenance budgets, split deadline diagnostics and committed-range gates; deep-code-review checks updated |
| [0554](spec-0554-seventeenth-review-study-guide-and-ledger.md) | Seventeenth-review study guide, ledger and schema v15 documentation reconciliation | implemented | R17 ledger/current findings, study-guide chapter 20, docs completeness test and schema v15/47-scenario reconciliation |
| [0555](spec-0555-worker-coordination-outside-server-mutex.md) | Move worker lease coordination outside the shared server mutex | implemented | Lock-free ClusterWiring worker helpers; webhook/digest/browser-push claim-renew-release outside mutex; gated-coordinator mutex availability regression; waiter block drops to 0.00 ms |
| [0556](spec-0556-durable-deferred-ownership-cleanup.md) | Durable deferred ownership cleanup across restarts | implemented | Schema v16 `cluster_deferred_ownership_cleanups` bounded queue, persist/load/delete helpers, retry loading durable entries after restart and durable-count diagnostics; restart regression |
| [0557](spec-0557-periodic-background-cluster-maintenance.md) | Periodic background cluster maintenance with resumable progress | implemented | `ClusterMaintenance` trait/report, PostgreSQL adapter slice, server attachment and web-router background task with cursor resumption; adapter and scheduler regressions |
| [0558](spec-0558-residual-closure-and-schema-16-rolling-rehearsal.md) | Residual closure, schema 6→16 rolling rehearsal and documentation reconciliation | implemented | Outside-mutex coordination, durable deferred cleanup, background maintenance and recorded schema 6→16 Docker rehearsal at 850af42; study guide chapter 21, ledger/current findings, schema v16/v49 tests and docs completeness test |
| [0559](spec-0559-clustered-projection-delta-copy-reuse-and-crdt-generation-updates.md) | Clustered projection deltas, baseline COPY reuse and in-place CRDT generation updates | implemented | Page-marker delta projection loader/server cache, baseline shared-block NULL JSON COPY reuse, in-place generation-aware CRDT replacement with regressions |
| [0560](spec-0560-larger-benchmark-reruns-and-residual-reconciliation.md) | Larger opt-in benchmark reruns and performance-residual reconciliation | implemented | Rerun clustered/amplification/CRDT generation benchmarks, recorded in performance roadmap; review ledger, study guide chapter 22, counts and docs completeness test reconciled |
| [0561](spec-0561-sqlite-page-marker-projection-deltas.md) | SQLite page-marker projection deltas | implemented | Transaction-local SQLite content markers and selective changed/removed page delta projection with regression |
| [0562](spec-0562-content-aware-baseline-copy-reuse.md) | Content-aware baseline COPY reuse for reparsed blocks | implemented | Block content comparison excluding children lets reparsed full snapshots reuse stored block JSON; regression verifies non-canonical row reuse |
| [0563](spec-0563-crdt-checkpoint-generation-reset.md) | CRDT checkpoint generations and stale-client reset protocol | implemented | Deterministic compact checkpoints with generation metadata, reset broadcasts, stale-update rejection, detailed sync/update transport and cluster propagation regressions |
| [0564](spec-0564-baseline-reuse-in-scoped-writes.md) | Baseline-aware scoped writes and single serialization of changed blocks | implemented | Scoped PostgreSQL and SQLite page/block/full writes reuse stored block JSON for unchanged blocks; changed/new blocks serialize once |
| [0565](spec-0565-cluster-adapter-marker-parity.md) | Cluster adapter marker parity and tested fallback | implemented | In-repo SharedStore harness computes markers and page deltas; explicit markerless adapter regression verifies coherent-snapshot fallback |
| [0566](spec-0566-stale-client-reset-rebase.md) | Stale-generation client reset rebasing and offline edit preservation | implemented | `CrdtSession::rebase_after_reset`, desktop reset recovery and UI/cluster transport use; offline block text edits rebased onto checkpoint snapshot with regression |

## 3. Work status

| Item | Where | Status |
| ---- | ----- | ------ |
| B5 — broader mock server + contract suite | spec-016 | **Implemented:** Axum adapter + `tests/web.rs` (spec-038) |
| A9 — settings row filtering inside the open section | spec-016 | **Implemented:** per-page row table and filtered rendering |
| B4 — derive the contract from public API docs | spec-016 / ADR-006 | **Reviewed 2026-11-08**; specs 030–038 implemented |
| B3 - own-account HAR | spec-016 | **Blocked** by the strict B1 scope; needs a new decision |
| v2 foundation | spec-030 | **Implemented:** versioning, errors, capabilities |
| v2 pagination | spec-031 | **Implemented:** cursor lists |
| v2 rich text/blocks | spec-032 | **Implemented:** rich text, metadata, children |
| v2 properties/data sources | spec-033 | **Implemented:** typed schema, values, migration |
| v2 views | spec-034 | **Implemented:** CRUD, filters/sorts, grouping |
| v2 comments/users/files | spec-035 | **Implemented:** comments, users, uploads |
| v2 webhooks | spec-036 | **Implemented:** subscriptions, signatures, retries, all documented events |
| v2 limits | spec-037 | **Implemented:** rate/size/block limits, retry policy |
| Persist the selected language | spec-028 follow-up | **Implemented:** device preferences persist language/locale formats (specs 184-187, 205) |
| Send or remove the invite message | spec-023 follow-up | Add `message` to `MemberDraft` or drop the UI field |
| Block-anchored inline comments | spec-026 follow-up | **Implemented:** anchored threads and per-block lists (specs 131, 136, 171-182) |
| Production auth / WebSocket / PostgreSQL / multi-node | ADR-003 / ADR-023 | **Implemented:** sessions/SQLite (039, 152), WebSocket/CRDT (040, 042, 043, 044), shared limits (041), optional PostgreSQL/Redis (137), and the multi-node coordination foundation (401-418) with fail-closed validation, revision leases, shared content, event distribution, worker fencing and cross-node CRDT/auth sync; production PostgreSQL shared adapters, startup wiring and two-node container rehearsal are implemented and verified (472-473); rolling migration with schema-derived labels, pending-publication recovery and blocked-write rollback was last recorded through schema 6→16 on 2026-12-27 (commit `850af42`, PostgreSQL 16.16, Redis 7.4.12, artifact `target/rolling-migration/summary.json`; 474, 485, 494, 496, 501, 538, 556, 557) and current schema is v16 (worker renewal identity, durable deferred cleanup and periodic resumable maintenance); thirteenth/fifteenth/sixteenth/seventeenth-review fencing, ownership-lifetime after delayed writes, publication timestamp default/repair/trigger/index, cursor-ahead reset, coherent projection reuse, clustered-request benchmarks, scoped/structural/COPY persistence, collaboration snapshot hashes, bounded pending-aware retention, modularized adapters, CRDT delta replacement/workloads, coherent projection snapshots, collaboration generation advancement, candidate-state and mandatory recovery isolation, bounded on-publish and independently committed budgeted maintenance cleanup, deadline-bounded post-commit validation, equivalent benchmark workloads, renewal operation identity, full-identity conditional cleanup, bounded/durable deferred ownership compensation, paged/budgeted resumable maintenance discovery, outside-mutex worker coordination, periodic background maintenance, retained gate logs and committed-range whitespace checks, measured server-lock hold, skills and ledgers are implemented and verified (475-558) |
| Specs 347-473 | spec/README.md | **Implemented:** email, media/video, web UI, Android build, credentials, webhooks, storage adapters, benchmarks, services, DTO/view narrowing, media lifecycle, documentation/error reconciliation and the seventh-review fixes through 419 |
| Web UI strategy | ADR-020 / spec 353 | **Decided:** DOM `/app` over shared contracts; no egui-WASM |
| Specs 420-858 | spec/README.md | **Implemented:** canonical architecture/documentation inventory, hardened bundle markers, eighth-review ordered durable cluster publication/recovery/failure classification, Android locale, video, editor, touch-scroll and network runtime verification, and ninth-review CRDT seed generation, cluster-safe collaboration/WebSocket authorization, pre-auth upload buffering, honest local backend resolution, settings localization review ledgers and tenth-review CRDT Unicode/catch-up, WS capability, cluster background writer, switch accessibility fixes, R10 ledger, eleventh-review ordered/federated CRDT reset recovery, capability refresh, webhook retry lease and orphan auth recovery, R11 ledger, documentation audit, sequential batch delivery, reusable Rust project skills, twelfth-review authoritative persisted collaborative generations (ADR-025, spec 461), typed webhook retry persistence outcomes (spec 462), recoverable membership/account reconciliation (spec 463), immutable account submissions plus close departure ownership (spec 464), bounded video range reads outside the server lock (spec 465), typed recovery outcomes/metrics plus generation benchmarks (spec 466), review ledger completeness/operational reassessment (spec 467), account operation controller plus server-settings pending localization/accessibility (spec 468), media range allocation/contention measurements (spec 469), independent multi-node operational verification plan (spec 470), external-image command override plus recorded operational smoke verification (spec 471), production PostgreSQL shared coordination adapters/startup wiring (spec 472), the passing independent two-container rehearsal with updated readiness evidence (spec 473), backward-compatible schema v7 plus the cross-version rolling migration rehearsal (spec 474), transaction-level PostgreSQL write fencing, consistent snapshots, worker generations, deadlines/DB time, concurrent init, subscription reset, durable publication identities, required integration gates, incremental row writes and distributed-correctness guidance (specs 475-484), schema v9 legacy/mixed publication identity recovery, coherent two-phase startup snapshots, same-lease expected-revision locking, post-lock lease/worker database time, deadline-bounded acquisition, deterministic departure clock/diagnostics and subscription reset tests, scoped page/block persistence, amplification benchmarks, bounded pending-aware identity retention (schema v10/ADR-026), dynamic rolling labels plus legacy/late publication recovery rehearsal, extended skills and the fourteenth-review ledger (specs 485-498), copy-on-write structural page-diff persistence (spec 499), schema v11 collaboration snapshot hashes, proactive identity sweep, shared PostgreSQL interleaving fixtures, CRDT encoding/hydration benchmark and modularized PostgreSQL adapters (spec 500), blocked-write rolling replacement rehearsal (spec 501), follow-up verification/measurement closure (spec 502), PostgreSQL COPY snapshot staging/server-side diff with borrowed block JSON projections and batched block upserts (spec 503), CRDT delta-only authoritative replacement plus corrected benchmark fixture (spec 504), execution-time/post-commit workspace and worker ownership lifetime, schema v12 timestamp default/repair, schema v13 legacy identity trigger, cursor-ahead reset, complete clustered request benchmarks and revision-aware projection reuse, schema v14 retention index/batched cleanup, COPY breakdown, long-lived CRDT measurements, subscription error propagation, shared ownership helpers, serialization equivalence, interrupted mixed-version rehearsal, contention matrix, fifteenth ledger/current-open-findings, skill/study-guide updates and compatibility windows (specs 505-523), coherent projection snapshot+marker capture and write-returned revisions, authoritative collaboration generation advancement, candidate-state collaboration persistence and rejected-mutation isolation, mandatory recovery/fail-closed after failed or uncertain persistence across six mutation paths, bounded on-publish identity cleanup and independently committed budgeted maintenance batches, deadline-bounded post-commit workspace/worker ownership validation with cleanup, equivalent warm/cold/peer-invalidated/recovery and incremental/full-state CRDT benchmark workloads with >=20-sample nearest-rank p95 assertions, sixteenth skills/study-guide/ledger plus schema 6→14 Docker rolling evidence (specs 524-538), seventeenth-review worker renewal operation identity with schema v15 `renewal_revision`, full job/owner/generation/revision conditional cleanup and overlapping/equal-expiry/reassignment matrices, shared bounded ownership cleanup with classified outcomes/metrics, durable schema v16 deferred workspace-cleanup recovery across restart with TTL fallback, deterministic paginated maintenance workspace discovery with independent row/workspace/batch/deadline budgets and restartable progress, periodic background resumable `ClusterMaintenance` without the server lock, split and tightened deadline tests, retained failed-gate logs plus committed-range whitespace checks, modularized PostgreSQL integration tests, measured server-lock hold and outside-mutex worker lease coordination, recorded schema 6→16 Docker rolling rehearsal at `850af42`, docs/skill/study-guide/ledger reconciliation and R17 completeness tests (specs 539-558), R18-R20 implementation and verification including the REST snapshot CRDT text-ordering follow-up and deterministic remote CRDT tests and R21 atomic mutation persistence and revision-safe MLS reconciliation and consistent post-recovery catalogs and unified idempotency identity and multi-range CRDT reconciliation and bounded idempotency retention and incremental issue lifecycle and recoverable package generations and tested artifact identity and cross-adapter mutation conformance and combined MLS recovery rehearsals and mixed-failure benchmark and recovery/conflict UX and storage architecture decision and end-to-end recovery rehearsal and cluster state-vector assertion stabilization and R23 integrity/accessibility/CRDT/client/package fixes and R24 fail-closed persistence recovery and durable effect publication and decode-before-acknowledgement and resource-bound recovery and reconciled-intent completion and binary-aware identities and idempotent fallback publication recovery and accessible conflict comparison and bounded pending mutation storage and R24 traceability and R25 uncertain-commit reconciliation and atomic upload cleanup and explicit intent lifecycle and recoverable composite comment submission and serialized fallback publishers and linear cached conflict comparison and R25 traceability and R26 persistence barrier recovery and client operation/staged-upload integrity and R26 traceability and R27 persistence admission/source revisions and composite operation integrity and R27 traceability and R28 visual determinism, revision propagation/replacements, replay projection refresh, upload identity/file reconciliation and desktop comment submission ownership and R28 traceability and R29 content-bound revisions, atomic snapshot outcomes, attachment identity, projection-pending recovery, centralized desktop confirmations, bounded submission registry, incremental page commands, transactional conformance, persistence module split, failure matrix, benchmarks, operational validation and R29 traceability (specs 559-775). See [current open findings](../docs/review-response.md#current-open-findings). |

## 4. Spec template

```markdown
# spec-NNNN — Short title

## Purpose and scope
What this session changes, and what it deliberately does not.

## Evidence
Pictures, public docs, code findings, requirements.

## Acceptance criteria
Given / When / Then.

## Test scenarios (written before implementation)
Which test crates and test names.

## Design
Where the code goes and why.

## Plan / tasks
- [ ] ...
```

## Desktop platform delivery

| Spec | Scope | Status |
| --- | --- | --- |
| [0567](spec-0567-platform-profile-directories.md) | Platform profile directories | implemented |
| [0568](spec-0568-desktop-startup-destinations.md) | Desktop startup destinations | implemented |
| [0569](spec-0569-input-and-ai-approvals.md) | Composer input and assistant approvals | implemented |
| [0570](spec-0570-native-client-launcher.md) | Native client launcher | implemented |
| [0571](spec-0571-native-server-tray.md) | Native server tray | implemented |
| [0572](spec-0572-browser-root-redirect.md) | Browser entry at the server root | implemented |
| [0573](spec-0573-background-launcher-viewports.md) | Background launcher viewports | implemented |
| [0574](spec-0574-documentation-truth-and-current-limitations.md) | Documentation truth and current limitations | implemented |
| [0575](spec-0575-release-v0-1-0-and-ghcr.md) | Release v0.1.0 and GHCR image publishing | implemented |
| [0576](spec-0576-data-safety-and-dogfooding-runbook.md) | Data safety and dogfooding runbook | implemented |
| [0577](spec-0577-typed-database-model-and-migration.md) | Typed database model and legacy migration | implemented |
| [0578](spec-0578-desktop-typed-database-schema-and-table.md) | Desktop typed database schema and table editor | implemented |
| [0579](spec-0579-persisted-typed-database-views.md) | Persisted typed database views in the desktop | implemented |
| [0580](spec-0580-relation-properties-and-backlinks.md) | Relation properties, relation cells and backlinks | implemented |
| [0581](spec-0581-decimal-number-values.md) | Exact decimal number values | implemented |
| [0582](spec-0582-formula-engine.md) | Safe formula engine | implemented |
| [0583](spec-0583-rollup-engine.md) | Rollup engine | implemented |
| [0584](spec-0584-offline-conflict-resolution.md) | Offline conflict resolution across checkpoint resets | implemented |
| [0585](spec-0585-browser-realtime-collaboration.md) | Browser real-time collaboration | implemented |
| [0586](spec-0586-android-physical-validation-protocol.md) | Android physical tablet validation protocol | implemented |
| [0587](spec-0587-openapi-contract.md) | OpenAPI 3.1 contract and conformance | implemented |
| [0588](spec-0588-scoped-integration-tokens.md) | Scoped integration tokens | implemented |
| [0589](spec-0589-sdks-and-n8n-integration.md) | TypeScript/Python SDKs and n8n integration | implemented |
| [0590](spec-0590-gallery-timeline-and-chart-views.md) | Gallery, Timeline and Chart views | implemented |
| [0591](spec-0591-benchmark-protocol.md) | Reproducible benchmark and comparison protocol | implemented |
| [0592](spec-0592-extension-model-decision.md) | Extension model decision | implemented |
| [0593](spec-0593-deferred-architecture-decisions.md) | Explicit deferral of large P2 architecture changes | implemented |
| [0594](spec-0594-sqlite-default-desktop.md) | SQLite as the default desktop workspace store | implemented |
| [0595](spec-0595-cargo-workspace-model-crate.md) | Cargo workspace with an independent domain crate | implemented |
| [0596](spec-0596-e2ee-vault.md) | End-to-end encrypted workspace vault | implemented |
| [0597](spec-0597-technical-study-guide-interview-programme.md) | Technical study guide: learning levels, questions and labs | implemented |
| [0598](spec-0598-remove-legacy-desktop-json-migration.md) | Remove legacy desktop JSON profile migration | implemented |
| [0599](spec-0599-streamline-technical-study-guide.md) | Streamline technical study guide and neutral framing | implemented |
| [0600](spec-0600-consistent-backup-and-uploads.md) | Consistent online backup of SQLite and uploads | implemented |
| [0601](spec-0601-restic-sftp-backup.md) | External Restic/SFTP backup job | implemented |
| [0602](spec-0602-backup-retention-and-isolation.md) | Backup retention, credential isolation and immutability | implemented |
| [0603](spec-0603-restore-drills-metrics-alerts.md) | Automated Restic restore drills, metrics and alerts | implemented |
| [0604](spec-0604-e2ee-threat-model-and-protocol.md) | E2EE threat model and OpenMLS/HPKE protocol decision | implemented |
| [0605](spec-0605-e2ee-device-identity-and-recovery.md) | E2EE device identity, HPKE envelopes and recovery | implemented |
| [0606](spec-0606-encrypted-workspace-mode-and-local-store.md) | Optional E2EE workspace mode and local ciphertext cache | implemented |
| [0607](spec-0607-encrypted-attachments.md) | Encrypted attachments and chunked media | implemented |
| [0608](spec-0608-e2ee-sharing-revocation-rotation.md) | E2EE sharing, MLS groups, revocation and rotation | implemented |
| [0609](spec-0609-encrypted-crdt-sync-and-rollback.md) | Encrypted CRDT sync log and rollback/equivocation detection | implemented |
| [0610](spec-0610-e2ee-local-search-history-export-ai-webhooks.md) | E2EE local search, history, export, AI policy and webhooks | implemented |
| [0611](spec-0611-e2ee-security-verification-and-recovery-gate.md) | E2EE security verification, recovery drills and release gate | implemented |
| [0612](spec-0612-postgres-multi-node-backup.md) | PostgreSQL multi-node backup and restore | implemented |
| [0613](spec-0613-configurable-backup-retention.md) | Configurable backup retention and tagging | implemented |
| [0614](spec-0614-desktop-e2ee-workspace-ui.md) | Desktop E2EE workspace UI and visual sharing | implemented |
| [0615](spec-0615-trusted-device-key-access.md) | Trusted-device key access across restarts | implemented |
| [0616](spec-0616-trusted-device-verification-codes.md) | Code-confirmed trusted-device verification | implemented |
| [0617](spec-0617-encrypted-write-boundary.md) | Reject conventional editor writes in encrypted workspaces | implemented |
| [0618](spec-0618-catalog-encryption.md) | Keep encrypted collaboration records separate across local catalog transitions | implemented |
| [0619](spec-0619-default-server-image.md) | Build the server runtime by default and pin container targets | implemented |
| [0620](spec-0620-stable-retention.md) | Group temporary Restic paths by stable host and tag for retention | implemented |
| [0621](spec-0621-backup-cycle-lock.md) | Release the Restic job lock before sleeping between backup cycles | implemented |
| [0622](spec-0622-revoked-recovery.md) | Detach revoked device identity during explicit recovery | implemented |
| [0623](spec-0623-resume-encryption.md) | Resume interrupted desktop setup from private credentials | implemented |
| [0624](spec-0624-legacy-enrollment.md) | Migrate only eligible legacy first-device records on snapshot load | implemented |
| [0625](spec-0625-pending-code-cleanup.md) | Reconcile local verification codes when challenges are replaced or retired | implemented |
| [0626](spec-0626-restore-smoke.md) | Initialize disposable Restic repositories and prepare container lock volumes | implemented |
| [0627](spec-0627-recoverable-pg-restore.md) | Publish verified media before database restore with a resumable marker | implemented |
| [0628](spec-0628-device-pairing.md) | Pair a new desktop through a signed public request before code confirmation | implemented |
| [0629](spec-0629-verified-envelope.md) | Deliver an opaque device envelope with a signed final verification | implemented |
| [0630](spec-0630-encrypted-share-boundary.md) | Encrypted sharing boundary | implemented |
| [0631](spec-0631-device-refresh.md) | Refresh visible device state and count only trusted devices for this member | implemented |
| [0632](spec-0632-remote-encryption-jobs.md) | Run remote encryption operations off the frame thread and bind results to the active session | implemented |
| [0633](spec-0633-device-module-boundaries.md) | Separate enrollment and verification handlers from workspace routing | implemented |
| [0634](spec-0634-desktop-recovery-drill.md) | Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery | implemented |
| [0635](spec-0635-deployment-rehearsal.md) | Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources | implemented |
| [0636](spec-0636-release-evidence.md) | Record the E2EE release boundary and require independent deployment evidence | implemented |

| [0637](spec-0637-documentation-layout.md) | Documentation layout and review evidence | implemented | R18 ledger, four-digit filenames and topic directories |

| [0638](spec-0638-encrypted-desktop-editor.md) | Native encrypted page editor | implemented | In-memory title and text editing with ciphertext saves and revision checks |
| [0639](spec-0639-durable-mls-device-state.md) | Durable MLS device state | implemented | Device-bound checkpoints and enrolled KeyPackage validation |
| [0640](spec-0640-atomic-mls-sharing.md) | Atomic MLS page sharing | implemented | Signed grants, optimistic revisions, delivery and ACL/epoch persistence |
| [0641](spec-0641-desktop-mls-sharing.md) | Desktop MLS sharing | implemented | Share panel, recipient onboarding, durable retry and shared editor |
| [0642](spec-0642-desktop-mls-revocation.md) | Desktop revocation and MLS rotation | implemented | Confirmed device revocation and explicit OpenMLS rekey |
| [0643](spec-0643-mls-recipient-pairing.md) | MLS recipient pairing and recovery ownership | implemented | Multi-device verification without a legacy content key and owner-only recovery |
| [0644](spec-0644-preserve-drafts-during-refresh.md) | Preserve encrypted drafts during remote refresh | implemented | Remote snapshot merged with active local draft and edit generation |
| [0645](spec-0645-mls-readmission.md) | Re-admit removed MLS devices | implemented | Lifecycle-aware OpenMLS Welcome replacement after removal |
| [0646](spec-0646-isolate-mls-page-failures.md) | Isolate MLS page failures during refresh | implemented | Per-page states, checkpoint rollback and valid-progress persistence |
| [0647](spec-0647-mls-save-confirmation.md) | Reconcile repeated MLS saves | implemented | Bounded save receipts and durable client retry of the same signed mutation |
| [0648](spec-0648-editor-conflict-resolution.md) | Resolve encrypted editor conflicts | implemented | Compare, save draft as new page and confirmed reload of the remote version |
| [0649](spec-0649-share-confirmed-revision.md) | Share only a confirmed encrypted revision | implemented | Access panel shows confirmed revision and blocks drafts/conflicts |
| [0650](spec-0650-revocation-impact.md) | Assess device revocation impact | implemented | Pre-confirmation impact diagnostic, emergency path and HTTP DELETE body fix |
| [0651](spec-0651-e2ee-architecture.md) | E2EE architecture and legacy retirement | implemented | ADR-030 defines E2EE native model, retired legacy paths and crate direction |
| [0652](spec-0652-recovery-policy.md) | Full E2EE recovery and device-loss policy | implemented | Incident recovery matrix documented and tied to recovery tests |
| [0653](spec-0653-consolidate-encrypted-pages.md) | Consolidate encrypted page snapshots | implemented | One revisioned snapshot writer shared by private and MLS page writes |
| [0654](spec-0654-remove-legacy-e2ee-flows.md) | Remove retired legacy E2EE flows | implemented | Vault, legacy attachments and legacy sync-log API persisted state removed |
| [0655](spec-0655-extract-ion-contract.md) | Extract ion-contract crate | implemented | Shared API request/response/error contract crate with dependency guard |
| [0656](spec-0656-extract-ion-e2ee.md) | Extract ion-e2ee crate | implemented | Cryptographic identity/envelope/MLS domain crate; ion-model stays pure data |
| [0657](spec-0657-extract-ion-client.md) | Extract ion-client crate | implemented | Typed core client crate with root facade extensions and dependency guard |
| [0658](spec-0658-persistence-ports.md) | Consolidate persistence ports and evaluate ion-storage | implemented | Ports split into store/ports.rs; ADR-031 defers extraction with criteria |
| [0659](spec-0659-extract-ion-server.md) | Extract ion-server contract crate | implemented | Route policy, capabilities and OpenAPI extraction with root facades |
| [0660](spec-0660-incremental-encrypted-sync.md) | Incremental encrypted page synchronization | implemented | Bounded catalog delta endpoint and cursor-based editor polling |
| [0661](spec-0661-mls-history-retention.md) | MLS history retention and stale-device recovery | implemented | Bounded transitions/floor, consumed-package index and atomic readmission |
| [0662](spec-0662-e2ee-benchmark.md) | E2EE catalog/device/history benchmark | implemented | Opt-in perf harness with recorded debug measurements |
| [0663](spec-0663-consolidate-docs-recovery.md) | Consolidate E2EE documentation and recovery evidence | implemented | Single feature-status matrix and docs contradiction regression |
| [0664](spec-0664-native-first-clients.md) | Native-first clients and web editor retirement | implemented | ADR-032 defines admin-only web portal and native editing ownership |
| [0665](spec-0665-separate-auth-account-routes.md) | Separate account and auth links from /app | implemented | Dedicated portal routes and token email URLs |
| [0666](spec-0666-admin-portal.md) | Minimal administrative web portal | implemented | Portal home/admin with account, invites, status, devices and no editing/key capabilities |
| [0667](spec-0667-remove-web-editor.md) | Remove web editor, search and content upload | implemented | Editor assets/routes removed; /app redirects to admin portal |
| [0668](spec-0668-review-pwa-push.md) | Retire PWA, browser push and residual web capabilities | implemented | Manifest/service worker/push API and persistence removed |
| [0669](spec-0669-consolidate-release-evidence.md) | Consolidate client distribution and release evidence | implemented | Native-first distribution policy and doc cleanup |
| [0670](spec-0670-e2ee-production-disclaimer.md) | E2EE production decision and README disclaimer | implemented | Production supported by decision; explicit disclaimer and outstanding audit |
| [0671](spec-0671-documentation-refresh.md) | Refresh documentation and technical study guide | implemented | E2EE/crate/native-portal study sections and current README/architecture/API docs |
| [0672](spec-0672-scripts-bilingual-layout.md) | Reorganize scripts by language with counterparts | implemented | scripts/powershell + scripts/bash parity; PowerShell and bash checks pass |
| [0673](spec-0673-client-server-packaging.md) | Package client and server for Linux, Android and Windows | implemented | Bilingual packaging scripts with manifest/checksums and Docker/cross paths |
| [0674](spec-0674-client-failover-ux.md) | Client server-endpoint failover and server settings UX | implemented | Multi-endpoint login/restore/runtime failover and settings status |
| [0675](spec-0675-android-physical-validation.md) | Physical Android validation and system-bar safe area | implemented | ADB physical smoke, IonActivity insets bridge and safe-area layout verified on SM-X230 |
| [0676](spec-0676-android-emoji-fonts.md) | Fix missing emoji glyphs on Android | implemented | Bundle egui monochrome emoji fonts; fidelity test and physical check |
| [0677](spec-0677-linux-android-multi-node.md) | Linux + Android multi-node redundancy rehearsal | implemented | PostgreSQL/Redis + adb reverse/forward, cross-node auth/pages/CRDT/media, node outage/restart verified |
| [0678](spec-0678-final-batch-consolidation.md) | Consolidate batch documentation and evidence | implemented | README/study guide sync for packaging, failover, Android safe area/emoji and multi-node; final gate recorded |
| [0679](spec-0679-android-physical-validation-completion.md) | Complete Android physical validation and fix offline sync/merge | implemented | SM-X230 IME/rotation/export/flush/history/offline merge/backup evidence; CRDT retry/merge tests; Windows Docker packaging verified |
| [0680](spec-0680-android-talkback-accessibility.md) | Android TalkBack accessibility bridge | implemented | AccessKit Android delegate, semantic tree/actions for page/sidebar/blocks/status/settings/overlays; physical SM-X230 TalkBack evidence |
| [0681](spec-0681-failover-idempotent-mutations.md) | Idempotent mutations across endpoint failover | implemented | Client Idempotency-Key, durable replay responses and retry-safe failover for v2 mutations (R20-01) |
| [0682](spec-0682-mls-pending-save-reconciliation.md) | Reconcile MLS pending saves without discarding newer drafts | implemented | Content fingerprint on pending save, reconcile old save before newer draft, refresh reconciles persisted pending saves (R20-02/03) |
| [0683](spec-0683-consistent-encrypted-catalog-snapshot.md) | Consistent encrypted catalog snapshot and cursor | implemented | Atomic catalog snapshot endpoint with matching cursor, used by full editor loads (R20-04) |
| [0684](spec-0684-unified-page-editability.md) | Unified page editability policy across inputs | implemented | `Page::editable()` guards render, commands and accessibility; locked/trashed/archived pages expose read-only disabled nodes (R20-05) |
| [0685](spec-0685-transactional-packaging-and-manifest-identity.md) | Transactional packaging, skip-build reuse and manifest identity | implemented | Staged package publication, Android skip-build APK reuse, shared manifest/checksum/archive verification and build identity metadata (R20-06/07) |
| [0686](spec-0686-server-smoke-version-header.md) | Server smoke sends the required v2 version header | implemented | Bash smoke workspace request includes `ion-of-notes-version`; release smoke passes (R20-08) |
| [0687](spec-0687-mls-device-recovery-ui.md) | MLS delayed device recovery actions in the desktop UI | implemented | Request recovery for stale devices, Recover device for full-access devices, reconciled entry/issue refresh (R20-09) |
| [0688](spec-0688-encrypted-editor-accessibility-projection.md) | Encrypted editor accessibility projection | implemented | TalkBack tree reflects E2EE pages/title/blocks/status/conflicts/read-only/recovery and edits drafts (R20-12) |
| [0689](spec-0689-incremental-mls-catalog-updates.md) | Incremental MLS catalog updates | implemented | Changed MLS pages refresh only affected pages; full snapshot reserved for reset/missing access (R20-10) |
| [0690](spec-0690-single-baseline-mls-checkpoint.md) | Reduce MLS refresh checkpoint cost with one baseline checkpoint | implemented | One baseline checkpoint plus replay of successful pages on failure preserves isolation (R20-11) |
| [0691](spec-0691-release-policy-documentation-consistency.md) | Separate product support from technical verification in docs | implemented | AGENTS/README/ADR-030/E2EE guide/historical specs reconcile spec 0670 production decision with outstanding audit (R20-14) |
| [0692](spec-0692-server-mutation-contract-and-coordinator-boundaries.md) | Extend ion-server contracts and guard coordinator boundaries | implemented | Mutation identity/outcome in ion-server with root facade, coordinator/presentation guards, ion-storage re-evaluation (R20-13) |
| [0693](spec-0693-mls-refresh-checkpoint-benchmark.md) | MLS refresh checkpoint scaling benchmark | implemented | Opt-in benchmark compares one-baseline checkpoint cost with legacy per-page loop for 10/50 groups (R20-11) |
| [0694](spec-0694-combined-mutation-and-recovery-rehearsals.md) | Combined mutation, restart and recovery rehearsals | implemented | Keyed block/comment/upload replay after SQLite restart plus failover/offline/MLS recovery regressions (R20-01/03/09/10) |
| [0695](spec-0695-packaged-apk-physical-validation.md) | Validate the physical tablet with the APK extracted from the package | implemented | Clean-source package verified directory/manifest/archive/extracted identity and TalkBack PASS on SM-X230 (R20-06) |
| [0696](spec-0696-rest-snapshot-crdt-order.md) | Preserve offline text ordering across REST snapshot reseeds | implemented | Minimal CRDT text diff keeps concurrent offline append after remote text; deterministic CRDT/remote regression tests |
| [0697](spec-0697-atomic-mutation-idempotency-persistence.md) | Atomic mutation effect and idempotency outcome persistence | implemented | Snapshot store commits workspace/collab/outcome atomically; durable outcome replay prevents duplicate pages after receipt failure (R21-01) |
| [0698](spec-0698-revision-safe-mls-save-reconciliation.md) | Revision-safe MLS pending save reconciliation | implemented | Acknowledged receipt revision is separated from current revision; unknown peer revision yields `MlsSaveConflict` instead of overwriting peer work (R21-02) |
| [0699](spec-0699-consistent-catalog-after-save-recovery.md) | Consistent catalog after pending save recovery | implemented | Pending-save reconciliation refreshes shared pages and invalidates snapshot/delta cursors so editor reloads a consistent catalog (R21-03) |
| [0700](spec-0700-unified-idempotency-identity.md) | Unified idempotency identity across adapters | implemented | Workspace/member/operation id key shared by memory and durable caches; payload mismatch returns 409 (R21-04) |
| [0701](spec-0701-multi-range-crdt-reconciliation.md) | Multi-range REST to CRDT text reconciliation | implemented | Myers character diff preserves unchanged middle segments and offline edit anchors across both-end REST changes (R21-05) |
| [0702](spec-0702-bounded-idempotency-cache.md) | Bounded idempotency cache and durable receipt retention | implemented | Entry/byte/TTL cache bounds, durable receipt timestamps/pruning, retention metrics and deployment env configuration (R21-08) |
| [0703](spec-0703-incremental-catalog-issue-lifecycle.md) | Incremental MLS catalog issue lifecycle | implemented | Per-entry catalog state and page-keyed issue replacement prevent duplicate issues and expose stale/recovery entries read-only (R21-09) |
| [0704](spec-0704-recoverable-package-generation-publication.md) | Recoverable package generation publication | implemented | Shared generation publisher switches package/archive through one atomic current pointer; failure preserves previous verified pair (R21-06) |
| [0705](spec-0705-tested-artifact-identity-verification.md) | Tested artifact identity verification | implemented | Explicit tested artifact path plus format and checksum validation rejects incompatible declared tested hashes (R21-07) |
| [0706](spec-0706-cross-adapter-mutation-conformance.md) | Cross-adapter mutation conformance suite | implemented | Shared idempotency contract exercised by memory, SQLite and opt-in PostgreSQL adapters (roadmap 0706) |
| [0707](spec-0707-combined-mls-recovery-rehearsals.md) | Combined MLS recovery and concurrency rehearsals | implemented | Lost ack, peer save, conflict rejection, consistent catalog refresh, post-refresh save and SQLite restart verified together (roadmap 0707) |
| [0708](spec-0708-mls-mixed-failure-benchmark.md) | MLS mixed-failure performance benchmark | implemented | Opt-in 50/200/1000-group benchmark with 0/10/50% failure ratios reports duration, replay operations and peak RSS (roadmap 0708) |
| [0709](spec-0709-collaborative-recovery-conflict-ux.md) | Collaborative recovery and draft conflict UX | implemented | Accessibility status announces conflict/stale/recovery states; draft-preserving conflict actions remain available (roadmap 0709) |
| [0710](spec-0710-storage-architecture-decision.md) | Storage architecture and crate extraction decision | implemented | ADR-031 amendment keeps adapters in root crate until transactional mutation, retention and conformance contracts stabilize (roadmap 0710) |
| [0711](spec-0711-end-to-end-operational-recovery.md) | End-to-end operational recovery rehearsal | implemented | Real Axum listener + SQLite restart/replay smoke test verifies keyed mutation replay, metrics and durable single effect (roadmap 0711) |
| [0712](spec-0712-cluster-state-vector-assertions.md) | Stabilize cluster CRDT state-vector assertions | implemented | Decoded/sorted state-vector comparison removes nondeterministic Yrs map-order test flake (R21 follow-up) |
| [0724](spec-0724-durable-ack-async-keyed-mutations.md) | Durable acknowledgement for asynchronous keyed mutations | implemented | Async keyed mutations flush durable writes before receipts, recover failed state and clear worker failure latch (R23-01) |
| [0725](spec-0725-accessible-conflict-confirmation.md) | Confirmed accessible encrypted conflict resolution | implemented | Shared conflict compare/request/confirm/cancel actions require confirmation before accessible reload discards draft (R23-02) |
| [0726](spec-0726-encrypted-block-editing-capabilities.md) | Unified encrypted block editing capabilities | implemented | Shared block plain-text policy preserves formatted/multi-span rich text read-only across UI/accessibility (R23-03) |
| [0727](spec-0727-anchor-preserving-bounded-text-diff.md) | Anchor-preserving bounded text diff fallback | implemented | Hierarchical longest-common-anchor fallback preserves CRDT item identity beyond Myers edit budget (R23-04) |
| [0728](spec-0728-typed-client-mutation-outcomes.md) | Typed committed-without-response client outcomes | implemented | Typed 410 outcome, pending-key reuse, durable typed responses and comment reconciliation prevent duplicates (R23-05) |
| [0729](spec-0729-recoverable-fallback-publication.md) | Recoverable fallback package publication | implemented | Journaled generation fallback publication recovers or rolls back after abrupt termination (R23-06) |
| [0730](spec-0730-mls-aware-conflict-copy-capability.md) | MLS-aware conflict copy capability | implemented | Private conflict copy requires explicit unlocked content-key capability in projection, dispatch and UI (R23-07) |
| [0731](spec-0731-fail-closed-persistence-recovery.md) | Fail-closed asynchronous persistence recovery | implemented | Failed async reload restores durable baseline, blocks mutations until coherent workspace/collab reload and worker confirmation (R24-01) |
| [0732](spec-0732-deferred-publication-until-durable.md) | Publish workspace effects only after durable acknowledgement | implemented | Deferred realtime/CRDT/snapshot/comment/webhook effects commit after async flush and discard on rejected mutations (R24-02) |
| [0733](spec-0733-decode-before-acknowledging-mutations.md) | Acknowledge mutations after typed response decoding | implemented | Client completes pending intent only after valid typed decoding; 2xx decode failures preserve the key and retry replays without duplication (R24-03) |
| [0734](spec-0734-resource-bound-mutation-recovery.md) | Resource-bound committed mutation recovery | implemented | Mutation outcomes record explicit resource identity; 410 exposes it and comments recover by id without heuristic guessing (R24-04) |
| [0735](spec-0735-complete-reconciled-intent.md) | Complete a reconciled client intent | implemented | Successful resource reconciliation clears the pending intent so a later identical submission becomes a new operation (R24-05) |
| [0736](spec-0736-binary-aware-mutation-identity.md) | Binary-aware mutation identity and upload retry | implemented | Pending identity hashes method/path/raw bytes/session context; distinct binary uploads get distinct keys after a lost response (R24-06) |
| [0737](spec-0737-idempotent-fallback-publication-recovery.md) | Idempotent fallback publication recovery | implemented | Per-artifact roll-forward/rollback recovery and synced journal preserve a verified pair across every move interruption and repeated recovery (R24-07) |
| [0738](spec-0738-accessible-conflict-comparison.md) | Accessible encrypted conflict comparison content | implemented | Shared comparison projection exposes local/remote titles, blocks and differences to graphical preview and AccessKit tree (R24-08) |
| [0739](spec-0739-bounded-pending-mutation-storage.md) | Bounded pending mutation storage | implemented | Digest-keyed pending identities with entry/byte/TTL budgets, metrics, fail-closed capacity and no full-body retention (R24-09) |
| [0740](spec-0740-r24-traceability-and-references.md) | R24 traceability and specification references | implemented | R24 ledger rows for 0731-0739 and corrected stale internal spec references and packaging recovery docs (R24 traceability) |
| [0741](spec-0741-uncertain-commit-reconciliation.md) | Reconcile uncertain commits with their durable outcome | implemented | Lost async commit acknowledgements reconcile matching durable outcome/revisions, publish deferred effects and unblock replay without restart (R25-01) |
| [0742](spec-0742-atomic-upload-cleanup-and-creation.md) | Isolate upload maintenance and make creation atomic | implemented | Upload validation precedes cleanup; expired-upload pruning and new upload commit once with the request outcome only after the effect (R25-02) |
| [0743](spec-0743-explicit-intent-lifecycle.md) | Separate new client intents from pending retries | implemented | Resource-path-aware pending identities are superseded by intervening successful resource mutations so A->B->A executes a new intent (R25-04) |
| [0744](spec-0744-recoverable-comment-submission.md) | Recoverable composite comment submission with attachments | implemented | Explicit submission operation id and confirmed-upload reuse make attachment comment retries produce one upload and one comment (R25-03) |
| [0745](spec-0745-serialized-fallback-publishers.md) | Serialize concurrent fallback publishers and recovery | implemented | Shared publication lock covers POSIX/fallback recover-stage-move-cleanup; concurrent publishers wait and recover after abrupt kill with owner journal metadata (R25-05) |
| [0746](spec-0746-linear-cached-conflict-comparison.md) | Linear cached E2EE conflict comparison | implemented | Id-indexed linear block comparison with shared Rc cache keyed by page/edit/revision and explicit invalidation on edits/reloads/switches/lock (R25-06) |
| [0747](spec-0747-r25-traceability.md) | R25 disposition and verification traceability | implemented | R25-01..06 ledger rows and final verification/deferred scope record (R25 traceability) |
| [0748](spec-0748-persistence-barrier-and-outcome-unknown.md) | Persistence barrier and unknown-outcome recovery | implemented | Ordered worker barrier drains timed-out writes before durable read; OutcomeUnknown preserves identity/effects; monotonic confirmation rejects stale revisions; full persistence/restart preserves delayed commit (R26-01/02) |
| [0749](spec-0749-client-operation-identity-and-staged-uploads.md) | Client operation identity, staged uploads and bounded cache | implemented | Slot-based supersession, key-matched completion, upload reference retention, staged send/complete resume and synchronized bounded cache indices (R26-03/04/05/06/07) |
| [0750](spec-0750-r26-traceability.md) | R26 disposition and verification traceability | implemented | R26-01..07 ledger rows mapped to specs 0748-0749 with final verification/deferred scope (R26 traceability) |
| [0751](spec-0751-persistence-admission-and-source-revisions.md) | Centralized persistence admission, source revisions and bounded recovery | implemented | All ordinary writes fail closed during non-healthy recovery; desktop snapshots validate source revision; barrier timeout performs no blocking diagnostic read (R27-01/02/03) |
| [0752](spec-0752-composite-operation-integrity.md) | Composite operation integrity, protected upload cache and idempotent completion | implemented | Subset slot supersession, protected cache backpressure, immediate submission progress, intermediate intent reconciliation and idempotent completed uploads (R27-04/05/06/07/08) |
| [0753](spec-0753-r27-traceability.md) | R27 disposition and verification traceability | implemented | R27-01..08 ledger rows mapped to specs 0751-0752, corrected internal references and final verification/deferred scope (R27 traceability) |
| [0754](spec-0754-visual-matrix-determinism.md) | Deterministic visual matrix date and locale isolation | implemented | Canonical media name asserted by prefix/eight-digit date/extension; poison-recovering locale lock keeps visual scenarios isolated (R28-08) |
| [0755](spec-0755-desktop-revision-propagation.md) | Propagate authoritative workspace revisions after incremental edits | implemented | Desktop `commit_edits` learns the local server revision after successful incremental PATCH writes; following structural snapshot persists edited content (R28-01) |
| [0756](spec-0756-revision-guarded-workspace-replacements.md) | Revision-guarded workspace replacements and snapshot operation identity | implemented | Same-workspace V1/V2 replacements validate current revision; snapshot submissions require coherent revisions and deduplicate/conflict-check operation ids; remote saves propagate revisions (R28-02/03) |
| [0757](spec-0757-replayed-projection-refresh.md) | Refresh current resource projections after replayed mutations | implemented | Replay-aware v2 calls preserve historical receipts but refetch current comment projection; composite retry returns newer read/reaction state instead of stale DTO (R28-04) |
| [0758](spec-0758-upload-stage-identity-and-file-change.md) | Stable upload stage identity and original attachment reconciliation | implemented | Submission create/complete operation ids replay lost creation responses; stored send fingerprint reconciles accepted bytes after local file change with no residual pending identity (R28-05/07) |
| [0759](spec-0759-desktop-comment-submission-ownership.md) | Desktop and worker comment submission ownership | implemented | Application retains intent-keyed submissions; local and worker flows execute `submit_comment_submission`, return updated state on errors and deduplicate uploads (R28-06) |
| [0760](spec-0760-r28-traceability.md) | R28 disposition, contract documentation and traceability | implemented | R28-01..08 ledger rows mapped to specs 0754-0759, stale references corrected, API contract and spec ranges updated (R28 traceability) |
| [0761](spec-0761-content-bound-revisions-and-reconciliation.md) | Content-bound workspace revisions and confirmation reconciliation | implemented | Revision digest bound to content/version; stale content replacements rejected; peer confirmations merged with local drafts (R29-01) |
| [0762](spec-0762-atomic-snapshot-outcome.md) | Atomic desktop snapshot effect and durable operation outcome | implemented | Snapshot and outcome commit/rollback together in one store transaction; both failure directions and restart replay verified (R29-02) |
| [0763](spec-0763-attachment-content-identity.md) | Immutable attachment content identity for recovered uploads | implemented | Original cache key/digest/length retained; changed local file creates new upload and original bytes remain intact (R29-03) |
| [0764](spec-0764-projection-pending-recovery.md) | Keep mutation intent open while projection refresh is pending | implemented | Replayed receipt leaves identity pending until refresh succeeds; historical comment create fallback removed (R29-04/05) |
| [0765](spec-0765-centralized-desktop-confirmations.md) | Centralized desktop confirmation and revision propagation | implemented | Local comment/page mutations and remote replace/save confirmations update active/committed revision and digest; duplicate incremental (R29-06/07) |
| [0766](spec-0766-bounded-comment-submission-registry.md) | Bounded session-scoped desktop comment submission registry | implemented | Digest identities, entry/byte/retention bounds, in-flight protection, permanent-error discard, cancellation and counters (R29-08) |
| [0767](spec-0767-incremental-duplicate-move-reorder.md) | Incremental duplicate, move and page-order commands | implemented | V2 duplicate/reorder commands with client/worker/local-desktop integration; fresh block/row ids and cycle-safe move retained |
| [0768](spec-0768-incremental-delete-restore-structure.md) | Incremental trash, restore and remaining structural paths | implemented | Explicit v2 trash/restore commands with version records; ordinary editor paths use PATCH/move/CRDT/incremental commands |
| [0769](spec-0769-shared-transactional-conformance.md) | Shared transactional snapshot/outcome conformance suite | implemented | Shared contract exercised by SQLite default test and opt-in PostgreSQL test target |
| [0770](spec-0770-persistence-coordinator-modules.md) | Split persistence coordinator outcome and snapshot helpers | implemented | Persistence module split into mod/outcomes/snapshots with unchanged diagram/contracts |
| [0771](spec-0771-consecutive-failure-matrix.md) | Consecutive failure and restart verification matrix | implemented | New combined peer/stale/restart and peer-create/local-duplicate/fetch confirmations tests plus mapped existing combined regressions |
| [0772](spec-0772-revision-receipt-traffic-benchmark.md) | Revision, snapshot receipt and remote-edit traffic benchmark | implemented | Opt-in digest/fingerprint/receipt/traffic harness; 100/1000-page and 10KiB/1MiB/10MiB cases measured |
| [0773](spec-0773-release-e2ee-accesskit-mls-benchmark.md) | Release-mode E2EE, AccessKit and MLS benchmark harness | implemented | Opt-in release harness for conflict/catalog/MLS and AccessKit frame projection with configurable sizes |
| [0774](spec-0774-operational-validation.md) | Operational PostgreSQL, Redis, Restic and platform validation | implemented | Local real Restic drill and PostgreSQL/Redis container validation executed with unrun items recorded |
| [0775](spec-0775-r29-traceability.md) | R29 disposition, guarantees and ion-storage re-evaluation | implemented | R29-01..08 ledger rows, four durable guarantees, module split and ADR-031 amendment |
| [0776](spec-0776-transactional-page-reorder.md) | Transactional page reorder validation | implemented | Complete permutation validated before moving pages; rejected reorder preserves all pages/blocks/comments/digest across later write and SQLite restart (R30-01) |
| [0777](spec-0777-three-way-reconciliation.md) | Three-way page, field and entity confirmation reconciliation | implemented | Field/block/entity-id three-way merge preserves independent same-page changes; same-field divergence reports explicit conflict with local draft (R30-02) |
| [0778](spec-0778-rejected-snapshot-recovery.md) | Recover rejected desktop snapshots on the same instance | implemented | Snapshot failure latch blocks full persist, reloads durable baseline on same-instance retry, clears failed state and persists once with outcome (R30-03) |
| [0779](spec-0779-page-patch-revision-confirmation.md) | Page PATCH edit revision and confirmation-pending recovery | implemented | Page edit tokens reject stale PATCH overwrites; returned tokens propagate through desktop saves; failed post-PATCH snapshot read retries read only (R30-04) |
| [0780](spec-0780-duplicate-after-pending-edits.md) | Duplicate a page only after its pending edits are confirmed | implemented | Duplicate is a flush boundary and defers until source baseline is confirmed; immediate Ctrl+D copies fresh title/blocks (R30-05) |
| [0781](spec-0781-logical-slot-supersession.md) | Logical slot supersession for reversible page commands | implemented | Trash/restore/delete/move/reorder carry logical slots so later confirmed intent supersedes uncertain receipts and trash -> restore -> trash leaves the page trashed (R30-06) |
| [0782](spec-0782-comment-submission-lifecycle-budget.md) | Comment submission lifecycle protection and progress budget accounting | implemented | Outcome-unknown/pending entries protect idempotency from eviction/expiry; every progress update enforces byte budget and keeps prior snapshot when over budget (R30-07, R30-08) |
| [0783](spec-0783-restore-recomposes-subpage-markers.md) | Restore recomposes subpage relationship markers idempotently | implemented | Restored parent/child relationships re-add missing ChildPage markers exactly once across repeated restore calls (R30-09) |
| [0784](spec-0784-typed-comment-errors.md) | Typed shared comment-operation errors through the remote worker | implemented | CommentErrorKind/CommentOperationError preserve permanent/retryable across local and remote paths; permanent failures cancel retained submissions (R30-10) |
| [0785](spec-0785-shared-confirmation-controller.md) | Shared confirmation, reconciliation and conflict controller | implemented | ConfirmationController merges three ways, records/clears conflicts, retains local draft and backs all desktop confirmation paths (R30-11) |
| [0786](spec-0786-v2-editor-commit-paths.md) | Reduce legacy PATCH/full-replace paths in the editor | implemented | Edit planner, remote worker save/replace and reset use v2 page PATCH/workspace PUT with version headers; legacy routes remain for compatibility |
| [0787](spec-0787-persistence-module-split.md) | Split persistence coordination into admission, worker and recovery | implemented | Persistence facade split into admission.rs, worker.rs and recovery.rs with preserved barriers/recovery behavior and architecture guard |
| [0788](spec-0788-expanded-transactional-conformance.md) | Expanded transactional adapter conformance | implemented | Shared contract covers collaboration round trips, preserved outcomes, scoped page/block writes and atomic outcomes across SQLite and opt-in PostgreSQL |
| [0789](spec-0789-parametrized-failure-matrix.md) | Parametrized operation and failure-state matrix | implemented | 4 operations x 4 fault states prove one durable effect, preserved edit revision and coherent digest after SQLite reopen |
| [0790](spec-0790-benchmark-methodology-fixes.md) | Correct benchmark methodology for revision, traffic and conflict checks | implemented | Coherent digest fixtures, real SQLite receipts/bytes, real Axum PATCH+confirmation traffic, real ConfirmationController conflicts and asserted AccessKit node cardinality (R30-11) |
| [0791](spec-0791-release-incremental-mutation-benchmark.md) | Release incremental mutation benchmark for a 10k-page workspace | implemented | Opt-in 10,000-page SQLite-backed PATCH benchmark with p50/p95, edit-token/page-preservation and reopen assertions |
| [0792](spec-0792-release-benchmark-results.md) | Recorded release E2EE, AccessKit, MLS and 10k mutation benchmarks | implemented | Full default release and revision/traffic/receipt harness runs recorded with asserted cardinalities and timings (R30-11) |
| [0793](spec-0793-external-r30-regressions.md) | External PostgreSQL and Restic R30 regression verification | implemented | Real Restic backup/drill passed; disposable PostgreSQL/Redis 57 tests plus external image /ready passed; cross-node fixture consumes PATCH edit tokens |
| [0794](spec-0794-r30-ledger-and-adr031.md) | R30 ledger, ADR-031 amendment and residual record | implemented | R30-01..R30-11/roadmap mapped to specs and evidence; current open findings list external residuals; ADR-031 and study guide updated |
| [0795](spec-0795-snapshot-dependency-ordering.md) | One pending structural snapshot and failure-blocked dependents | implemented | Second snapshot awaits durable confirmation with WouldBlock; rejected snapshot failure rejects queued dependent writes/collab until baseline recovery (R31-01) |
| [0796](spec-0796-centralized-page-edit-revision.md) | Centralized page edit revisions for every write path | implemented | Copy-on-write commit boundary and CRDT projection advance changed page edit tokens; stale PATCHes after CRDT/trash/full replace rejected and state persists (R31-02) |
| [0797](spec-0797-structural-full-persistence.md) | Complete full persistence for multi-page structural mutations | implemented | Structural create/delete/move/trash/restore/reorder persist complete snapshots; order, subtree flags and parent markers survive SQLite reopen with coherent digest (R31-03) |
| [0798](spec-0798-reconciliation-order-merge.md) | Three-way reconciliation of page, block and collection order | implemented | Remote-only reorder and leading block insertion survive merge; merge(base,base,confirmed)==confirmed; incompatible reorders report order conflict (R31-04) |
| [0799](spec-0799-conflict-autosave-suspension.md) | Suspend autosave during conflicts and require explicit resolution | implemented | Conflicted save state blocks commit_edits; explicit keep-local/keep-remote resolution clears conflicts and resumes independent saving (R31-05) |
| [0800](spec-0800-descendant-lifecycle-supersession.md) | Supersede pending intents for all affected subtree pages | implemented | Confirmed parent trash/restore/delete completes descendant lifecycle slots; lost child trash intent invalidated and later child trash executes fresh (R31-06) |
| [0801](spec-0801-attempt-outcome-separation.md) | Separate current attempt state from durable submission outcome | implemented | Retry begins as attempt-in-flight without clearing prior outcome-unknown; unqueued retry keeps protection, capacity backpressure and same operation id (R31-07) |
| [0802](spec-0802-recovery-metadata-reserve.md) | Reserve budget space for essential upload recovery metadata | implemented | Recovery metadata reserve replaces presentation growth accounting; confirmed upload progress fits initial-size budget and resumes with preserved ids/state (R31-08) |
| [0803](spec-0803-local-comment-error-classification.md) | Classify local comment failures and protect registry capacity | implemented | LocalRejected classification discards fresh missing-file/encode failures while preserving prior uncertainty; 64 bad submissions leave registry empty and valid comment accepted (R31-09) |
| [0804](spec-0804-v2-non-creating-edits-above-limit.md) | Allow non-creating V2 edits above the block limit | implemented | Limit check only blocks positive block additions; 999/1000/1001 title/favourite/text/remove edits pass while excess creation remains 403 (R31-10) |
| [0805](spec-0805-shared-entity-mutation-plan.md) | Shared entity-change plan for workspace mutations | implemented | `WorkspaceMutationPlan` derives changed/removed pages, order and metadata once and feeds revision bumping + cluster scope resolution |
| [0806](spec-0806-structural-adapter-conformance.md) | Structural mutation conformance across SQLite and PostgreSQL | implemented | Shared contract verifies reorder, subtree trash/restore, markers and coherent digest across durable reopen; SQLite passes, PostgreSQL target compiles |
| [0807](spec-0807-heterogeneous-failure-matrix.md) | Failure matrix with heterogeneous intermediate operations | implemented | Reorder/restart, CRDT/stale-PATCH, subtree trash-restore/child-trash and replace/stale-PATCH chains verify final state and digest after SQLite reopen |
| [0808](spec-0808-deterministic-property-tests.md) | Deterministic property tests for reconciliation and persistence | implemented | Generated workspaces verify reconciliation identities/page sets and 24-step API mutation chains keep digest and reopened SQLite equal to memory |
| [0809](spec-0809-incremental-remote-confirmation.md) | Incremental remote save confirmation | implemented | `/api/v2/workspace/confirmation` returns metadata/order/changed pages/cursor/reset flag; remote worker uses it with full fallback, avoiding full workspace GET after page saves |
| [0810](spec-0810-shared-conflict-resolution-policy.md) | Shared conflict-resolution policy for conventional and E2EE editors | implemented | ConflictPolicy gates autosave; shared KeepLocal/KeepRemote/SaveAsCopy choices drive conventional resolution and encrypted editor actions |
| [0811](spec-0811-operational-capacity-adr.md) | ADR replacing legacy commercial-plan semantics with operational capacity | implemented | ADR-033 decides deployment-configured capacity and compatibility window; capacity errors use neutral server-capacity wording |
| [0812](spec-0812-release-remote-save-benchmark.md) | Release benchmark for complete remote save path with idempotency | implemented | Real RemoteRest client PATCH+incremental confirmation benchmark reports request/confirmation/workspace bytes and p50/p95; remote state reuses cursor |
| [0813](spec-0813-concurrent-write-contention-benchmark.md) | Concurrent incremental SQLite write contention benchmark | implemented | Multi-thread idempotent V2 PATCH contention harness reports throughput/p50/p95/max and verifies persisted titles/digest after reopen |
| [0814](spec-0814-semantic-restore-integrity.md) | Semantic integrity validation after workspace restore | implemented | Read-only pre-publish restore checks digest, page tree/trash consistency, markers, upload bodies and comment attachment references; corrupted bundle rejected |
| [0815](spec-0815-external-r31-regressions.md) | External PostgreSQL/Redis and Linux+Android R31 failover verification | implemented | Docker PostgreSQL/Redis smoke (4+53+1 tests, image /ready) and physical SM-X230 Linux+Android node rehearsal passed with Redis rate keys and either-node-offline recovery |
| [0816](spec-0816-native-platform-validation.md) | Native Android validation for R31 artifact; Windows external | implemented | Fresh SM-X230 APK clean install/launch/first-frame/logcat passed; Windows native install explicitly unrun in Linux environment |
| [0817](spec-0817-traceable-artifact-publication.md) | Traceable publication of current validated artifacts | implemented | Verified package/archive manifest binds clean source commit and tested APK SHA-256; hashes recorded in packaging docs |
| [0818](spec-0818-r31-ledger-and-storage-reevaluation.md) | R31 ledger, ADR-031 re-evaluation and final gates | implemented | Complete R31 disposition/residual record; final-gate fixes for synchronous replace persistence and snapshot edit revisions; quality 1,042, all-targets 1,130, external smoke and benchmarks green |
| [0819](spec-0819-incremental-confirmation-entity-scope.md) | Incremental confirmation covers every changed entity | implemented | Confirmation scopes record canonical mutation-plan page ids; trashed descendants, moves, markers and duplicates reconstruct equal full workspace |
| [0820](spec-0820-confirmation-digest-and-cursor.md) | Validate reconstruction digest and confirmation cursor | implemented | `apply_to` recomputes digest and rejects mismatches; remote cursor advances only after verified installation |
| [0821](spec-0821-server-owned-edit-revisions.md) | Server-owned monotonic edit revisions | implemented | Replacement preserves unchanged revisions, advances modified pages from persisted baseline regardless of incoming token and rejects stale PATCH |
| [0822](spec-0822-ancestor-coherent-restore.md) | Coherent subtree restore with trashed ancestors | implemented | Descendant restore activates required ancestor chain and markers while sibling subtrees stay trashed |
| [0823](spec-0823-shared-workspace-integrity.md) | Shared workspace structural integrity validator | implemented | Shared validator rejects duplicate/missing parents, cycles, active-under-trash and missing markers; wired to replace/import/snapshot/restore |
| [0824](spec-0824-backup-semantic-verification.md) | Semantic verification before backup publication | implemented | Staged backup validates digest and hierarchy before publication; restore still rejects tampered bundles |
| [0825](spec-0825-persistent-conflict-state.md) | Persistent conflict state across confirmations | implemented | Confirmation updates remote version but retains unresolved conflicts/context until explicit clear; UI stays Conflicted |
| [0826](spec-0826-resource-field-conflict-resolution.md) | Resource/field conflict resolution and postcondition | implemented | Pure resolver applies conflicted fields/blocks/order/entities/deletions only, preserves independent edits, removes remote-deleted page and verifies integrity |
| [0827](spec-0827-conventional-conflict-ui.md) | Conventional conflict comparison and resolution UI | implemented | Content panel compares local/remote conflicts, offers keep-local/remote/save-copy, requires remote confirmation and localizes en/pt-BR/eo |
| [0828](spec-0828-accessible-conflict-resolution.md) | Accessible and keyboard conflict resolution | implemented | AccessKit tree exposes compare/keep-local/save-copy/remote confirm/cancel and preview values; keyboard shortcuts drive same flow |
| [0829](spec-0829-durable-encrypted-e2ee-drafts.md) | Durable encrypted E2EE conflict drafts | implemented | Conflict drafts stored ciphertext-only in private blob store, restored as conflicted after restart and deleted on resolution |
| [0830](spec-0830-shared-editing-cycle.md) | Shared recovery/edit cycle controller | implemented | Model lifecycle drives Clean/Dirty/Saving/Confirmation/Conflicted/Recovery transitions for conventional and E2EE editors |
| [0831](spec-0831-postgres-tokio-drop-panic.md) | Fix PostgreSQL/Tokio drop panic | implemented | Backtrace traced to sync Postgres client drop on Tokio worker; pool defers runtime drops and webhook worker holds weak server |
| [0832](spec-0832-preserved-node-logs-and-panic-detection.md) | Preserve node logs and detect panics | implemented | Numbered per-start Linux/Android logs, summary run paths/hashes and panic assertion; full physical rehearsal clean |
| [0833](spec-0833-shared-redis-quota-and-client-failover.md) | Shared Redis quota and real client failover | implemented | Env-configured Redis workspace quota; 6+4 accepted, both 429 then reset across Linux+Android; real remote client fails over to secondary shared-store node |
| [0834](spec-0834-artifact-bound-operational-evidence.md) | Bind validation evidence to published hashes | implemented | Evidence bundles under commit/artifact hash with logs/checksums; package verify reports matching APK/server components and rejects mismatches |
| [0835](spec-0835-deterministic-sequence-invariants.md) | Deterministic command-sequence invariants | implemented | 36-step sequence verifies integrity/digest/revision/confirmation/durability/backup-restore on memory+SQLite and opt-in PostgreSQL |
| [0836](spec-0836-confirmation-validation-and-independent-writers.md) | Confirmation validation and independent writer benchmark | implemented | Benchmark validates full equality/digest each save with sibling/structural deltas and phase/p99/fallback metrics; independent SQLite writer harness passes reopen checks |
| [0837](spec-0837-android-physical-protocol-and-recovery.md) | Android physical protocol and recovery rehearsal | implemented | `--protocol` lifecycle checks plus current-build SM-X230 and Linux+Android operational recovery rehearsal evidence |
| [0838](spec-0838-r32-ledger-and-publication-criteria.md) | R32 ledger, ADR-031 and publication criteria | implemented | Complete R32 disposition/residual record; final artifact evidence bound to clean commit and package verify reports validated components |
| [0839](spec-0839-page-parent-mutation-admission.md) | Reject create/move with trashed or invalid parents | implemented | Create/move validate parent existence and trash state before mutation; rejected operations leave workspace unchanged |
| [0840](spec-0840-patch-structural-field-admission.md) | Reject structural fields through PATCH | implemented | PATCH rejects parent/trash changes and validates page candidate integrity before mutation; content PATCH remains valid |
| [0841](spec-0841-recreated-page-edit-revision-tombstone.md) | Recreated page edit-revision tombstone | implemented | Deleted page revisions persist as tombstones; recreated ids start above tombstone and reject pre-delete tokens |
| [0842](spec-0842-normalized-mutation-responses.md) | Normalized mutation responses | implemented | PATCH no-op preserves revision, create/duplicate/import initialize policy revision before response; response matches GET and stays usable |
| [0843](spec-0843-shared-mutation-pipeline.md) | Shared mutation admission pipeline | implemented | Create/update/move/duplicate prepare candidate through shared integrity+revision normalization before response/persistence |
| [0844](spec-0844-mutation-response-conformance.md) | Mutation response conformance | implemented | Page mutation responses match GET, keyed replay, SQLite reopen and backup/restore across create/PATCH/move/duplicate/replace |
| [0845](spec-0845-durable-e2ee-conflict-copy-pending.md) | Durable E2EE conflict copy transition | implemented | Pending encrypted copy record and original draft retained until durable copy save; cleanup only after confirmation |
| [0846](spec-0846-idempotent-conflict-copy-recovery.md) | Idempotent conflict-copy recovery | implemented | Restart restores pending copy and saves once; stale completed records clean without duplicate pages or resurrected conflict |
| [0847](spec-0847-mls-recipient-local-draft-recovery.md) | MLS recipient local draft recovery | implemented | Private per-device local draft key protects/restores drafts when workspace content key unavailable |
| [0848](spec-0848-normalize-successive-conflicts.md) | Normalize successive conflicts | implemented | Remote page/block deletion supersedes prior field/block conflicts; title-then-delete resolves KeepRemote removing page |
| [0849](spec-0849-typed-conflict-projection.md) | Typed conflict projection | implemented | `ConflictTarget` drives accurate local/remote values for all fields/settings/order/entities; save-as-copy gated by capability |
| [0850](spec-0850-event-driven-draft-lookup.md) | Event-driven E2EE draft lookup | implemented | Per-page lookup states, one-shot copy index and cached local key yield zero private reads over stable frames |
| [0851](spec-0851-restore-gate-and-sanitize-evidence.md) | Restore gate and sanitize evidence | implemented | Raw evidence removed; public bundles filter app logs and remove serial/absolute paths; physical smoke writes application log |
| [0852](spec-0852-validate-evidence-results-and-protocol.md) | Validate evidence results/protocol | implemented | Bind/verify require protocol v1, passed status and all required physical/operational checks; failed evidence rejected |
| [0853](spec-0853-atomic-evidence-run-history.md) | Atomic evidence run history | implemented | Evidence runs staged and renamed atomically under run-id; previous runs preserved, duplicate/unsafe ids rejected |
| [0854](spec-0854-physical-edit-recovery-conflict.md) | Physical Android edit/recovery/conflict protocol | implemented / verified | Disposable server + controllable proxy automate IME edit force-stop/background retention, offline retry and non-overlapping merge on SM-X230 |
| [0855](spec-0855-deterministic-sequence-matrix.md) | Deterministic sequence adapter matrix | implemented / verified | Shared 36-step runner asserts response-GET/integrity/digest/revision/confirmation invariants on memory, SQLite, HTTP and PostgreSQL |
| [0856](spec-0856-e2ee-frame-confirmation-subtree-benchmarks.md) | E2EE frame/confirmation/subtree benchmarks | implemented / verified | Opt-in release benchmarks cover encrypted editor frames, accumulated confirmation deltas and large subtree structural operations with cardinality/equality/integrity checks |
| [0857](spec-0857-maintenance-worker-prolonged-outage-rehearsal.md) | Maintenance/worker/prolonged outage rehearsal | implemented / verified | PostgreSQL test and Docker two-node rehearsal verify deferred cleanup/publication prune, worker generation takeover and 4 s full-cluster outage recovery |
| [0858](spec-0858-r33-ledger-and-final-gates.md) | R33 ledger and final gates | implemented / verified | Complete R33 disposition/residual record, ADR-031/study-guide, final package evidence and post-commit gates; final-gate clippy/E2EE lookup/frame-fixture fixes |
| [0713](spec-0713-conflict-safe-encrypted-workspace-locking.md) | Conflict-safe encrypted workspace locking | implemented | Preserve both versions until explicit resolution (R22-01) |
| [0714](spec-0714-bounded-crdt-text-reconciliation.md) | Bounded CRDT text reconciliation | implemented | Cap Myers trace memory and retain small multi-range edits (R22-02) |
| [0715](spec-0715-encrypted-editor-save-policy.md) | Encrypted editor save policy | implemented | Shared writable-entry and conflict guard across desktop, accessibility and lifecycle actions (R22-09) |
| [0716](spec-0716-desktop-local-storage-recovery.md) | Desktop local storage recovery | implemented | Start a separate durable profile after SQLite rejects an existing local database |
| [0717](spec-0717-desktop-title-bar-pointer-ownership.md) | Desktop title bar pointer ownership | implemented | Window movement starts in unused title strip space and controls own their clicks |
| [0718](spec-0718-typed-page-creation-replay.md) | Typed page creation replay | implemented | Replay the original page after response receipt loss and expose absent bodies as structured errors (R22-03) |
| [0719](spec-0719-memory-mutation-identity-retention.md) | In-memory mutation identity retention | implemented | Response eviction preserves duplicate suppression and fingerprint rejection (R22-04) |
| [0720](spec-0720-durable-mutation-retention.md) | Durable mutation retention | implemented | Expire the HTTP outcome and receipt under one deadline and preserve pending publications (R22-05) |
| [0721](spec-0721-strict-idempotency-cache-budget.md) | Strict idempotency response cache budget | implemented | Oversized bodies bypass the cache and shrinking the budget evicts oversized singletons (R22-06) |
| [0722](spec-0722-recoverable-initial-package-migration.md) | Recoverable initial package migration | implemented | Verify a legacy copy before atomic public link conversion and recover from an interrupted conversion (R22-07) |
| [0723](spec-0723-mls-session-refresh-benchmark.md) | MLS sharing session refresh benchmark | implemented | Time real catalog delivery with cold, warm and pruned-history samples (R22-08) |

## 5. Rules

1. Keep each spec focused. For a batch, commit each verified item locally and continue to the next.
2. Acceptance criteria are observable, not implementation steps.
3. Test scenarios are listed before implementation.
4. A spec that changes behavior updates `docs/requirements.md`; a new entity
   updates `docs/data-model.md`; a new route updates `docs/api-contract.md`.
5. A completed spec is committed in the same session with a message naming it.
6. A retired spec keeps a status note at the top and is not silently rewritten.
7. Historical plans keep their checkboxes honest: `[x]` only when the item is
   actually done, with a note when a later spec completed it.
