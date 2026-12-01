# Spec index — ion-of-notes

Every feature starts here. A spec is the boundary of one working session:
nothing outside its scope is built in that session. This index is the map; the
individual files are the source of truth for their scope and acceptance
criteria.

## 1. Lifecycle

```mermaid
flowchart TD
    IDEA[Request, bug or review finding] --> WRITE[Write spec-NNN]
    WRITE --> TESTS[Write failing tests]
    TESTS --> RED[Observe red]
    RED --> IMPL[Implement]
    IMPL --> GREEN[Observe green]
    GREEN --> DOCS[Update requirements, data model, ADR, docs]
    DOCS --> SHOT[Compare --screenshot if UI changed]
    SHOT --> CHANGELOG[Add CHANGELOG entry]
    CHANGELOG --> COMMIT[Commit naming the spec]
    COMMIT --> DONE[Status: implemented]
    WRITE --> SPLIT{Too large for one session?}
    SPLIT -->|yes| NEXT[Split into spec-NNN+1]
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

## 2. Index

| Spec | Title | Status | Notes |
| ---- | ----- | ------ | ----- |
| [001](spec-001-project-foundation.md) | Project foundation, documentation, build skeleton | implemented | Rules, docs, Cargo skeleton |
| [002](spec-002-domain-model.md) | Workspace domain model, page tree, search | implemented | Tests now live in `tests/model.rs` (spec-008) |
| [003](spec-003-workspace-server.md) | Workspace server, API, persistence, loopback | implemented | Core routes and HTTP adapter |
| [004](spec-004-client-layer.md) | API client used by the desktop UI | implemented | `Client<A: WorkspaceApi>` |
| [005](spec-005-desktop-ui.md) | Desktop window, blocks, table, search, theme | implemented | First UI |
| [006](spec-006-screenshot-mode.md) | Screenshot option for visual checks | implemented | `--screenshot` |
| [007](spec-007-free-and-open-for-all.md) | Free and open for all | **retired** | Superseded by ADR-003 (accounts, no marketing card) |
| [008](spec-008-modular-architecture.md) | Modular architecture, separated tests | implemented | Tests moved to `tests/`, `WorkspaceStore` port |
| [009](spec-009-visual-fidelity.md) | Visual fidelity against the reference pictures | implemented | 29 at the time; the set is now 98 plus 72 screenshots |
| [010](spec-010-architecture-guidelines.md) | Architecture guidelines and composition root | implemented | `src/app.rs`, ADR-002 |
| [011](spec-011-collaborative-server.md) | Self-hosted client/server, decided API | implemented | First slice; `CollabStore` closed in spec-019 |
| [012](spec-012-interaction-polish.md) | Frameless window, tabs, shortcuts, Ollama | implemented | `shortcuts.rs`, `ollama.rs` |
| [013](spec-013-interaction-polish-and-modularity.md) | Interaction polish, bugs, modularity | implemented | ADR-004, `switcher`, `page_icon` |
| [014](spec-014-bug-fixes-and-improvements.md) | Bug fixes and improvements | implemented | Batch of editor/settings/UI fixes |
| [015](spec-015-hardening-and-performance.md) | Hardening, missing surfaces, performance | implemented | Settings filter, versions, cache, atomic save |
| [016](spec-016-architecture-follow-up-and-observation.md) | Architecture follow-up and clean-room observation | **plan** | A1–A10 done; B1/B2/B4 done; B3 blocked; B5 pending |
| [017](spec-017-ui-modularization.md) | UI modularization refactor | implemented | `ui/commands`, `view`, `input`, `apply`, `render/*`, `dialogs/*` |
| [018](spec-018-domain-and-infrastructure-modularization.md) | Domain and infrastructure modularization | implemented | `model/*`, `collab/export.rs`, `server/http.rs` |
| [019](spec-019-collaboration-persistence.md) | Collaboration persistence | implemented | `CollabStore`, `collab.json` |
| [020](spec-020-per-page-writes-and-debounce.md) | Per-page writes and debounce | implemented | `PageDiff`, `CommitPlan`, 250 ms |
| [021](spec-021-quality-and-concurrency-baseline.md) | Quality and concurrency baseline | implemented | `ClientError::Encode`, concurrent `--serve`, CI, fmt |
| [022](spec-022-workspace-index-and-version-retention.md) | Workspace index and version retention | implemented | `WorkspaceIndex`, 50 versions/page |
| [023](spec-023-add-members-sharing-dialog.md) | Add members / sharing dialog | implemented | Functional Share popover |
| [024](spec-024-library-views.md) | Library views | implemented | Recents/Favorites/Shared/Private, More menu |
| [025](spec-025-settings-pages.md) | Settings pages | implemented (Sidebar page retired 2026-11-12) | General/People/Offline, persisted settings; sidebar layout lives in customize mode |
| [026](spec-026-page-actions-and-comments.md) | Page actions and comments | implemented | TOC, discussions, archive, copy contents |
| [027](spec-027-onboarding-and-templates.md) | Onboarding and templates | implemented | Purpose modal, starter catalog |
| [028](spec-028-i18n-coverage.md) | Internationalization coverage | implemented | en / pt-BR / eo key tables |
| [029](spec-029-documentation-and-contributor-guide.md) | Documentation and contributor guide | implemented | Documentation hub and review |
| [030](spec-030-api-v2-foundation.md) | API v2 foundation: versioning, errors, capabilities | implemented | `/api/v2`, `ApiError`, capabilities, request IDs |
| [031](spec-031-pagination.md) | Cursor pagination and list responses | implemented | `ListResponse`, opaque cursors, client helpers |
| [032](spec-032-rich-text-and-blocks.md) | Rich text and the block model | implemented | RichText, metadata, children, block endpoints |
| [033](spec-033-page-properties-and-data-sources.md) | Page properties and data sources | implemented | Typed properties, databases, data sources, migration |
| [034](spec-034-views-and-database-layouts.md) | Views and database layouts | implemented | View CRUD, filters/sorts, board/calendar grouping |
| [035](spec-035-comments-users-and-files.md) | Comments, users and files | implemented | Comment CRUD, users, file uploads |
| [036](spec-036-webhooks-and-event-delivery.md) | Webhooks and event delivery | implemented | Subscriptions, signatures, retries, all documented events |
| [037](spec-037-limits-and-operations.md) | Limits, rate limiting and operations | implemented | Rate/size/block limits, retry policy, operational errors |
| [038](spec-038-axum-web-server-and-contract-suite.md) | Axum web server and contract suite | implemented | Axum/Tokio adapter, B5 contract suite, graceful shutdown |
| [039](spec-039-sessions-and-sqlite-storage.md) | Sessions, Argon2id and SQLite storage | implemented | SQLite ports, login/logout/session, JSON migration |
| [040](spec-040-realtime-websocket-change-feed.md) | Real-time WebSocket change feed and presence | implemented | WS auth, backlog resume, change broadcast, presence |
| [041](spec-041-tls-webhooks-and-shared-limits.md) | TLS webhooks and shared rate limits | implemented | ureq/rustls sender, SQLite rate-limit store |
| [042](spec-042-yrs-crdt-merge.md) | Yrs CRDT text merge | implemented | Per-page Yrs text, WebSocket sync/update, projection |
| [043](spec-043-client-yrs-and-awareness.md) | Client-side Yrs and awareness | implemented | UI session, in-process CRDT, carets/selections |
| [044](spec-044-remote-websocket-client.md) | Remote WebSocket client transport | implemented | ureq REST + background WS, `--server`/`--token` |
| [045](spec-045-server-login-settings-ui.md) | Server login and settings UI | implemented | Server URL/email/password, connect/disconnect |
| [046](spec-046-module-boundary-refactor.md) | Module boundaries for server, model and command metadata | implemented | Facades, `server/routes`, `server/handlers`, `model/*` |
| [047](spec-047-use-case-seam-and-server-state.md) | Use-case seam, capability metadata and server sub-state | implemented | Shared `server/usecases`, `route_capability`, grouped state |
| [048](spec-048-build-performance-and-desktop-feature-seam.md) | Build performance and the desktop feature seam | implemented | Default-on `desktop` feature, core/desktop test passes, lean debug info |
| [049](spec-049-ui-client-modularization.md) | UI and client modularization | implemented | Command families, settings pages, content split, client retry |
| [050](spec-050-server-container-and-compose.md) | Server-only binary and Compose deployment | implemented | `ion-of-notes-server`, Dockerfile, `compose.yml` |
| [051](spec-051-container-hardening-and-deployment-operations.md) | Container hardening and deployment operations | implemented | Loopback bind, read-only root, Caddy example, deployment guide |
| [052](spec-052-deployment-hardening-ii.md) | Deployment hardening II | implemented | `/ready`, `/metrics`, Docker secret, multi-arch bake, CI container smoke |
| [053](spec-053-supply-chain-and-tooling.md) | Supply-chain and tooling baseline | implemented | Pinned toolchain/actions/images, Renovate, `cargo audit` |
| [054](spec-054-webhook-reliability.md) | Webhook reliability | implemented | Persistent outbox, worker, dead-letter/requeue, metrics |
| [055](spec-055-remote-mode-ux.md) | Remote-mode UX | implemented | Remembered session, background connect, startup restore |
| [056](spec-056-production-compose-and-tls.md) | Production Compose and TLS manifest | implemented | Caddy TLS stack, local TLS test, optional backup profile |
| [057](spec-057-ui-quality-and-interaction-fidelity.md) | UI quality and interaction fidelity | implemented | Phased layout, editor, icon, sidebar/workspace and settings fixes |
| [058](spec-058-multi-workspace-persistence.md) | Multi-workspace persistence | implemented (desktop catalog) | Desktop catalog, JSON migration, switcher, create/rename/delete/switch |
| [059](spec-059-app-bar-app-menu-and-sidebar-animation.md) | App bar, app menu and sidebar animation | implemented | Sidebar-width container, notification/compose, sectioned menu, animated sidebar |
| [060](spec-060-editor-picker-and-ai-responsiveness.md) | Editor, picker and AI responsiveness | implemented | Release-based drop, virtualized emoji grid, centered icons, async AI |
| [061](spec-061-settings-polish-and-number-time-formats.md) | Settings polish and number/time formats | implemented | Close/rail/scrollbar padding, working number and time formats |
| [062](spec-062-customizable-sidebar-sections.md) | Customizable sidebar sections and shortcuts | implemented | Row settings/exclude/drag, Add shortcut/section menus, sidebar tabs |
| [063](spec-063-sidebar-menus-breadcrumbs-and-gutter.md) | Sidebar menus, breadcrumbs and gutter alignment | implemented | Menu anchoring, breadcrumb padding, gutter centering, idle chevrons |
| [064](spec-064-block-editor-drop-targets-and-enter-split.md) | Block editor drop targets and Enter split | implemented | Gap-based drops, Enter creates a block, localized placeholder |
| [065](spec-065-page-icon-letter-fallback.md) | Page icon letter fallback | implemented | Empty icon uses the uppercase title letter everywhere |
| [066](spec-066-search-and-new-tab-filters.md) | Search and new-tab filters | implemented | Title only, Created by, In, Has comments, show/hide; remove Ask AI |
| [067](spec-067-runtime-smoke-tests.md) | Runtime smoke tests | implemented | Real listener, headless binary, Docker Compose smoke |
| [068](spec-068-header-icons-and-emoji-rendering.md) | Header, icons and emoji rendering | implemented | Breadcrumb centering, empty-icon fallback, emoji alignment/perf |
| [069](spec-069-dialog-sizing-scrolling-and-fixed-close.md) | Dialog sizing, scrolling and fixed close | implemented | Auto-shrink, rail/content scroll, border scrollbar, foreground close |
| [070](spec-070-sidebar-tabs-drag-and-remove.md) | Sidebar tabs, drag and remove | implemented | Sidebar tabs, section/shortcut drag, remove actions |
| [071](spec-071-popover-positioning-and-inbox.md) | Popover positioning and inbox | implemented | Anchored menus and full-height inbox panel |
| [072](spec-072-centralized-ui-metrics.md) | Centralized UI metrics | implemented | Constants-only layout module, even spacing scale, shared sidebar tokens |
| [073](spec-073-authentication-boundary.md) | Authentication boundary and security hardening | implemented | v1 auth, no production owner token, login limits, request caps, timeouts |
| [074](spec-074-atomic-persistence.md) | Atomic workspace and collaboration persistence | implemented | SnapshotStore port, SQLite transaction, reload after failure |
| [075](spec-075-webhook-ssrf-hardening.md) | Webhook SSRF hardening | implemented | Private-host policy and delivery-time DNS guard |
| [076](spec-076-principal-authorization.md) | Principal-aware authorization | implemented | Role capabilities, page shares, owner-only routes |
| [077](spec-077-review-response.md) | Review response documentation and roadmap | implemented | Security/authorization/persistence/performance docs and finding map |
| [078](spec-078-route-policy-table.md) | Central route policy table | implemented | One table for capability, block limit, owner-only and page scope |
| [079](spec-079-shared-crdt-helpers.md) | Shared CRDT text helpers | implemented | `crdt_text` module and model block-tree walkers |
| [080](spec-080-sidebar-decomposition.md) | Sidebar rendering decomposition | implemented | Sidebar shell plus customize/default/bottom functions |
| [081](spec-081-refactoring-roadmap.md) | Refactoring roadmap and implementation notes | implemented | Implemented/deferred refactors and next slices |
| [082](spec-082-request-pipeline-stages.md) | Request pipeline stages | implemented | Version/auth/limits/capability/authorization stages |
| [083](spec-083-workspace-api-segregation.md) | WorkspaceApi interface segregation | implemented | RequestTransport + CollabTransport |
| [084](spec-084-client-resource-modules.md) | Resource-oriented client modules | implemented | Client split by resource |
| [085](spec-085-transport-adapter-split.md) | Transport adapter split | implemented | `server/web/` and `remote/` modules |
| [086](spec-086-refactoring-round-ii.md) | Refactoring round II | implemented | Status and deferred roadmap |
| [087](spec-087-typed-handler-errors-and-comments.md) | Typed handler errors and comments use case | implemented | `HandlerResult`, comments use case, feature-specific handler |
| [088](spec-088-search-state-and-view.md) | SearchState and SearchView grouping | implemented | Search runtime/view fields grouped |
| [089](spec-089-typed-handlers-remaining.md) | Typed handlers for remaining families | implemented | User/file, blocks, databases, views, webhooks, auth |
| [090](spec-090-complete-typed-handlers.md) | Complete typed handler conversion | implemented | CRDT, lists and shared adapters |
| [091](spec-091-server-service-modules.md) | Server service modules | implemented | Auth/webhook logic under `server/services/` |
| [092](spec-092-sharing-state-and-view.md) | SharingState and SharingView grouping | implemented | Sharing/invite runtime and view fields grouped |
| [093](spec-093-collaboration-state.md) | CollaborationState grouping | implemented | CRDT/realtime/awareness runtime fields grouped |
| [094](spec-094-ai-and-server-state.md) | AiState and ServerState grouping | implemented | AI and server-login runtime/view fields grouped |
| [095](spec-095-settings-state-and-view.md) | SettingsState and SettingsView grouping | implemented | Settings dialog/preference runtime and view fields grouped |
| [096](spec-096-narrow-settings-views.md) | Narrow settings view models | implemented | Settings pages receive only their slice |
| [097](spec-097-performance-harness.md) | Deterministic performance harness | implemented | Opt-in 1k/10k/50k block timings |
| [098](spec-098-sidebar-commands.md) | Group sidebar commands | implemented | `SidebarCmd` behind `Command::Sidebar` |
| [099](spec-099-dto-domain-separation.md) | Separate block and comment DTOs | implemented | `model/dto/` owns the v2 shapes |
| [100](spec-100-domain-events.md) | Domain events for webhook writes | implemented | `DomainEvent` + `notify` |
| [101](spec-101-frame-mutation-gating.md) | Skip idle-frame workspace snapshots and diffs | implemented | Optional undo snapshot + gated commit diff |
| [102](spec-102-normalized-emoji-filter.md) | Normalize the emoji query once | implemented | One lowercase pass per catalog scan |
| [103](spec-103-cursor-index.md) | Index remote cursors by block | implemented | `O(blocks + cursors)` lookup per page |
| [104](spec-104-search-body-reuse.md) | Reuse the search body text | implemented | One body build per page |
| [105](spec-105-ui-frame-tracing.md) | Trace the UI frame sections | implemented | `tracing` spans for view/commands/render/commit |
| [106](spec-106-shared-expanded-set.md) | Share the expanded page set | implemented | `Arc<HashSet<String>>` in state/view |
| [107](spec-107-bounded-awareness-channel.md) | Bound the remote awareness channel | implemented | Capacity 64 with latest-value drop |
| [108](spec-108-remote-request-worker.md) | Background remote request worker | implemented | Search/save/replace/CRDT off the UI thread |
| [109](spec-109-incremental-search-cache.md) | Incremental search document cache | implemented | Dirty-page re-indexing |
| [110](spec-110-block-viewport-culling.md) | Block height cache and viewport culling | implemented | Offscreen blocks/rows skipped after measurement |
| [111](spec-111-read-snapshots.md) | Immutable v1 read snapshots | implemented | Workspace/pages reads outside the server mutex |
| [112](spec-112-cursor-geometry-cache.md) | Cache remote cursor geometry | implemented | Text-width cache per block/font/index |
| [113](spec-113-estimated-block-heights.md) | Estimate uncached block heights | implemented | First-frame far-below blocks skipped |
| [114](spec-114-incremental-sqlite-persistence.md) | Incremental SQLite page persistence | implemented | Metadata + one row per page |
| [115](spec-115-resource-scoped-authorization.md) | Resource-scoped authorization | implemented | Nested resources, projections, CRDT and WebSocket |
| [116](spec-116-operational-hardening.md) | Operational hardening and hot paths | implemented | Proxy trust, fail-closed bind, rate limits, search/UI/SQLite |
| [117](spec-117-webhook-outbox-isolation.md) | Webhook outbox outside the workspace lock | implemented | Queue, prepare/send/apply, no I/O under the mutex |
| [118](spec-118-query-window-pagination.md) | Query-window pagination | implemented | Index selection and page windows, no full-row clone |
| [119](spec-119-block-height-index.md) | Block height index | implemented | Fenwick tree, visible-window rendering |
| [120](spec-120-http-auth-seam-and-parser-hardening.md) | HTTP auth seam and parser hardening | implemented | One authentication seam; bounded parsing |
| [121](spec-121-single-serving-path.md) | Single serving path | implemented | `serve_on` hands the listener to Axum |
| [122](spec-122-offline-awareness-queue.md) | Offline awareness queue | implemented | One-entry pending cursor flushed on reconnect |
| [123](spec-123-galley-remote-caret.md) | Galley-based remote caret overlay | implemented | Row-accurate caret and multi-line selection |
| [124](spec-124-workspace-sync-observability.md) | Workspace and sync observability | implemented | Pages/blocks/version/sync metrics |
| [125](spec-125-workspace-invariant-fuzz.md) | Workspace invariant fuzz | implemented | Deterministic mixed-mutation invariants |
| [126](spec-126-lock-contention-harness.md) | Lock-contention harness | implemented | Opt-in 8-thread read/write p50/p95 |
| [127](spec-127-windows-session-acl.md) | Windows session-file DACL | implemented | Owner-only ACL before the token write |
| [128](spec-128-portable-docs-gate.md) | PowerShell-free docs gate | implemented | Markdown checks in `tests/docs.rs` + `quality.sh` |
| [129](spec-129-sqlite-concurrent-instances.md) | SQLite concurrent instances | implemented | Busy timeout + bounded schema retry |
| [130](spec-130-release-artifacts.md) | Tagged release artifacts | implemented | Linux server + Windows desktop/server on `v*` |
| [131](spec-131-inline-comment-anchors.md) | Inline comment block anchors | implemented | Validated block/text range on comments |
| [132](spec-132-async-remote-crud.md) | Asynchronous remote CRUD | implemented | Create/delete/invite/share/version restore on the worker |
| [133](spec-133-per-block-persistence.md) | Per-block SQLite persistence | implemented | One block row per edit; page JSON without blocks |
| [134](spec-134-crdt-structure-properties-rows.md) | CRDT structure/properties/rows | implemented | Yrs maps for block order, page properties and row cells |
| [135](spec-135-desktop-crdt-operations.md) | Desktop CRDT operations | implemented | Session seeds/projects and plans object-map updates |
| [136](spec-136-inline-comment-threads.md) | Inline comment threads | implemented | Anchored threads rendered in the page panel |
| [137](spec-137-postgres-and-redis.md) | PostgreSQL and Redis adapters | implemented | Optional persistence/auth + shared rate limits |
| [138](spec-138-resource-moves-and-uploads.md) | Resource moves and upload ownership | implemented | Destination write checks + durable upload bodies |
| [139](spec-139-collaboration-durability.md) | Collaboration durability and resync | implemented | Non-destructive load, durable outbox, reset signal |
| [140](spec-140-awareness-ssrf-and-ws-budget.md) | Awareness, SSRF and WS budget | implemented | Session identity, special ranges, message budget |
| [141](spec-141-typing-and-overlay-latency.md) | Typing and overlay latency | implemented | Incremental CRDT updates, no background render |
| [142](spec-142-actor-identity-and-session-errors.md) | Actor identity and session errors | implemented | Member attribution and 503 on store failure |
| [143](spec-143-read-view-outside-lock.md) | Read view outside the workspace lock | implemented | Shared authorization macro + v1 projection after unlock |
| [144](spec-144-block-page-index.md) | Block-to-page index | implemented | Derived map with verified fallback |
| [145](spec-145-session-cache.md) | Bounded session cache | implemented | TTL + FIFO cap, invalidated on logout |
| [146](spec-146-patch-based-undo.md) | Patch-based undo | implemented | Page patches for typing, snapshots for structure |
| [147](spec-147-sidebar-virtualization.md) | Viewport-limited sidebar tree | implemented | Flat rows, clip-limited painting |
| [148](spec-148-websocket-tickets.md) | Single-use WebSocket tickets | implemented | Header or ticket; query tokens rejected |
| [149](spec-149-release-checksums.md) | Release checksums | implemented | `SHA256SUMS` after both platforms |
| [150](spec-150-v2-snapshot-reads.md) | V2 reads from an immutable snapshot | implemented | Version-keyed snapshot outside the lock |
| [151](spec-151-publish-snapshot-on-write.md) | Publish read snapshots on write | implemented | Arc snapshot published by writes; opt-in and throttled |
| [152](spec-152-account-lifecycle.md) | Account registration and passwords | implemented | Invite registration, change and owner reset |
| [153](spec-153-browser-ui.md) | Browser UI | implemented | Embedded login/pages/blocks/search app |
| [154](spec-154-deepwiki-documentation-review.md) | DeepWiki documentation review | implemented | Adopted findings and reconciled stale claims |
| [155](spec-155-third-review-hardening.md) | Third-review hardening | implemented | Invite tokens, proxy trust, TLS, uploads, locks, WS |
| [156](spec-156-emoji-picker-warmup.md) | Emoji picker warm-up | implemented | Font-stack opt, progressive glyph warm-up, background restored |
| [157](spec-157-block-selection-toolbar.md) | Two-stage select-all and selection toolbar | implemented | Ctrl+A text→blocks, inline/block formats, turn-into menu |
| [158](spec-158-rich-inline-toolbar.md) | Rich inline toolbar, comments and reactions | implemented | Color/link/equation, comments, reactions, undo, delete-all |
| [159](spec-159-icon-centering.md) | Optical icon centering and invite card | implemented | Ink-bound glyph centering, auto-height invite card |
| [160](spec-160-ui-magic-numbers.md) | Centralize remaining UI layout numbers | implemented | Picker/dialog/avatar/toolbar/library/database tokens |
| [161](spec-161-sidebar-invite-gap.md) | Sidebar invite card gap and labels | implemented | 8 px switcher gap, non-selectable card text |
| [162](spec-162-stable-toolbar-anchor.md) | Stable floating-toolbar anchor | implemented | Anchor follows the text, not the toolbar rect |
| [163](spec-163-inline-vs-block-formatting-and-emoji-variants.md) | Inline styles, empty-block Backspace, emoji variants | implemented | Text-only styles, caret hand-off, centered filter, gender/skin tones |
| [164](spec-164-material-icon-package.md) | Material Symbols icon package | implemented | Package chrome icons, searchable page catalog, `shape:` migration |
| [165](spec-165-subpage-lists-and-trash.md) | Subpage lists, trash and sidebar creation | implemented | Child-page markers, trash/restore, no sidebar New page |
| [166](spec-166-library-peek-modes.md) | Library peek modes | implemented | Side default, center/full/new-tab switch, reset on close |
| [167](spec-167-library-context-menu.md) | Library context menu and rename | implemented | Favorites/icon/rename/new tab/peek/copy/move/trash, last editor |
| [168](spec-168-emoji-categories-and-localization.md) | Emoji categories and localization | implemented | Sections, active bar, recent, CLDR descriptions |
| [169](spec-169-custom-emoji-upload.md) | Custom emoji, upload and paste | implemented | Generic assets, SVG rasterization, clipboard, SSRF checks |
| [170](spec-170-page-header-comments-and-sidebar-icons.md) | Page header, comments and sidebar icons | implemented | Add icon/cover/comment, comment actions, discussion peek, blank/filled glyph |
| [171](spec-171-character-anchored-comments-and-counters.md) | Character-anchored comments and block counters | implemented | Multi-range anchors, per-block counters, floating threads |
| [172](spec-172-comment-markers-and-sidebar-crash.md) | Comment markers, Notion details and sidebar crash | implemented | Yellow markers, count header, filled icons, safe sidebar |
| [173](spec-173-replies-in-side-peek-and-comment-spacing.md) | Replies in the side peek and comment spacing | implemented | Reply threads, shared composer, toolbar and sidebar fixes |
| [174](spec-174-inline-comment-send-from-toolbar.md) | Inline comment send from the floating toolbar | implemented | Target re-publish, visible failure, CRDT regression |
| [175](spec-175-local-v2-authentication.md) | Local v2 authentication for comments and blocks | implemented | Tokenless local v2, strict sessions |
| [176](spec-176-per-block-comment-lists.md) | Per-block comment lists, hover markers and send icon | implemented | Hover marker, send icon, one multi-block thread |
| [177](spec-177-toolbar-and-notion-comment-polish.md) | Toolbar reliability and Notion comment polish | implemented | Toolbar rect, one reaction, emoji grid, borderless composer |
| [178](spec-178-shared-emoji-filter-and-comment-chrome.md) | Shared emoji filter, aligned chrome and mention menu | implemented | Shared filter, counter offset, mention popup, icon actions |
| [179](spec-179-reaction-chips-and-picker-reuse.md) | Reaction chips, shared picker and comment layout polish | implemented | Aggregated reactions, full picker reuse, alignment, attachments |
| [180](spec-180-picker-components-and-reaction-polish.md) | Picker components, implicit add-block and reaction polish | implemented | Tab components, block reactions, local dates |
| [181](spec-181-inline-comment-focus-and-picker-parity.md) | Inline comment focus and picker container parity | implemented | Range focus, counter offset, shared picker height, shared chips |
| [182](spec-182-comment-persistence-and-frame-cost.md) | Comment persistence, frame cost and shared surfaces | implemented | State API, worker writes, cached projection, interval sweep, shared components |
| [183](spec-183-anchor-rebase-block-undo-and-async-persistence.md) | Anchor rebasing, block undo and background local persistence | implemented | TextEdit mapping, focused-block undo, async store worker |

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
| Persist the selected language | spec-028 follow-up | Add to `WorkspaceSettings` or local config |
| Send or remove the invite message | spec-023 follow-up | Add `message` to `MemberDraft` or drop the UI field |
| Block-anchored inline comments | spec-026 follow-up | Model + tests |
| Production auth / WebSocket / PostgreSQL | ADR-003 | **Sessions + SQLite (039), WebSocket (040), TLS webhooks/shared limits (041), Yrs CRDT (042), client awareness (043), remote WS client (044) and login UI (045) done;** next: PostgreSQL, password reset |

## 4. Spec template

```markdown
# spec-NNN — Short title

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

## 5. Rules

1. One spec is one working session. Split rather than sprawl.
2. Acceptance criteria are observable, not implementation steps.
3. Test scenarios are listed before implementation.
4. A spec that changes behavior updates `docs/requirements.md`; a new entity
   updates `docs/data-model.md`; a new route updates `docs/api-contract.md`.
5. A completed spec is committed in the same session with a message naming it.
6. A retired spec keeps a status note at the top and is not silently rewritten.
7. Historical plans keep their checkboxes honest: `[x]` only when the item is
   actually done, with a note when a later spec completed it.








