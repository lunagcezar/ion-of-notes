# Spec index — ion-of-notes

Every feature starts here. Each spec covers one implementation cycle. A batch
runs as many cycles as needed within the same request. This index is the map; the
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
    COMMIT --> MORE{More requested items?}
    MORE -->|yes| WRITE
    MORE -->|no| DONE[Verify batch and report commits]
    WRITE --> SPLIT{Too large for one spec?}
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

### Recent specs (184-290)

| Spec | Title | Status | Notes |
| ---- | ----- | ------ | ----- |
| [184](spec-184-personal-settings.md) | Personal settings | implemented | See `CHANGELOG.md` and the spec |
| [185](spec-185-personal-settings-row-alignment.md) | Personal settings row alignment | implemented | See `CHANGELOG.md` and the spec |
| [186](spec-186-multilingual-spellcheck.md) | Multilingual spellcheck | implemented | See `CHANGELOG.md` and the spec |
| [187](spec-187-localization-formats.md) | Localization formats | implemented | See `CHANGELOG.md` and the spec |
| [188](spec-188-calendar-week-start.md) | Calendar week start | implemented | See `CHANGELOG.md` and the spec |
| [189](spec-189-mobile-browser-preferences.md) | Mobile browser preferences | implemented | See `CHANGELOG.md` and the spec |
| [190](spec-190-browser-push.md) | Browser push while the workspace is closed | implemented | See `CHANGELOG.md` and the spec |
| [191](spec-191-weekly-email-digests.md) | Weekly workspace email digest | implemented | See `CHANGELOG.md` and the spec |
| [192](spec-192-dictionary-import-dialog.md) | Hunspell dictionary import dialog | implemented | See `CHANGELOG.md` and the spec |
| [193](spec-193-page-spelling.md) | Page-wide spelling marks | implemented | See `CHANGELOG.md` and the spec |
| [194](spec-194-cross-block-drag.md) | Drag selection across blocks | implemented | See `CHANGELOG.md` and the spec |
| [195](spec-195-dictionary-management.md) | Dictionary management | implemented | See `CHANGELOG.md` and the spec |
| [196](spec-196-breadcrumb-layout.md) | Compact breadcrumbs | implemented | See `CHANGELOG.md` and the spec |
| [197](spec-197-window-close-position.md) | Window controls at the upper-right | implemented | See `CHANGELOG.md` and the spec |
| [198](spec-198-window-resize-targets.md) | Resize targets for the custom window frame | implemented | See `CHANGELOG.md` and the spec |
| [199](spec-199-block-toolbar-anchor.md) | Floating toolbar for block selections | implemented | See `CHANGELOG.md` and the spec |
| [200](spec-200-cross-block-text-selection.md) | Character selection across blocks | implemented | See `CHANGELOG.md` and the spec |
| [201](spec-201-selection-toolbar-right.md) | Right-align the floating selection toolbar | implemented | See `CHANGELOG.md` and the spec |
| [202](spec-202-page-header-alignment.md) | Page header alignment and Share hover | implemented | See `CHANGELOG.md` and the spec |
| [203](spec-203-toolbar-submenu-adjacency.md) | Keep selection submenus next to the toolbar | implemented | See `CHANGELOG.md` and the spec |
| [204](spec-204-email-delivery-check.md) | Test delivery of notification email | implemented | See `CHANGELOG.md` and the spec |
| [205](spec-205-profile-and-email-settings.md) | Profile photo and email delivery settings | implemented | See `CHANGELOG.md` and the spec |
| [206](spec-206-workspace-settings.md) | Workspace settings | implemented | See `CHANGELOG.md` and the spec |
| [207](spec-207-workspace-import.md) | Workspace imports | implemented | See `CHANGELOG.md` and the spec |
| [208](spec-208-page-update-email.md) | Page update email | implemented | See `CHANGELOG.md` and the spec |
| [209](spec-209-workspace-icon.md) | Workspace image icon | implemented | See `CHANGELOG.md` and the spec |
| [210](spec-210-desktop-page-navigation.md) | Desktop page navigation and Library controls | implemented | See `CHANGELOG.md` and the spec |
| [211](spec-211-page-cover-editor.md) | Page cover editor | implemented | See `CHANGELOG.md` and the spec |
| [212](spec-212-desktop-navigation-alignment.md) | Desktop navigation and cover alignment | implemented | See `CHANGELOG.md` and the spec |
| [213](spec-213-desktop-control-density.md) | Desktop control density and hover targets | implemented | See `CHANGELOG.md` and the spec |
| [214](spec-214-people-management.md) | People management and shared tab styles | implemented | See `CHANGELOG.md` and the spec |
| [215](spec-215-desktop-surfaces.md) | Desktop editor and surface corrections | implemented | See `CHANGELOG.md` and the spec |
| [216](spec-216-desktop-control-consistency.md) | Desktop control consistency and motion | implemented | See `CHANGELOG.md` and the spec |
| [217](spec-217-sidebar-presets-navigation.md) | Sidebar presets and desktop navigation | implemented | See `CHANGELOG.md` and the spec |
| [218](spec-218-sidebar-interactions-autoscroll.md) | Sidebar interactions and autoscroll | implemented | See `CHANGELOG.md` and the spec |
| [219](spec-219-peek-drafts-and-settings.md) | Center peek, child drafts, and settings controls | implemented | See `CHANGELOG.md` and the spec |
| [220](spec-220-shared-local-ai-transport.md) | Shared local AI transport | implemented | See `CHANGELOG.md` and the spec |
| [221](spec-221-ai-test-readiness.md) | AI test readiness and response progress | implemented | See `CHANGELOG.md` and the spec |
| [222](spec-222-ordered-persistence.md) | Ordered asynchronous persistence | implemented | See `CHANGELOG.md` and the spec |
| [223](spec-223-durability-acknowledgments.md) | Durability acknowledgments | implemented | See `CHANGELOG.md` and the spec |
| [224](spec-224-workspace-restart-recovery.md) | Recover workspace content at desktop startup | implemented | See `CHANGELOG.md` and the spec |
| [225](spec-225-transactional-workspace-transitions.md) | Transactional workspace transitions | implemented | See `CHANGELOG.md` and the spec |
| [226](spec-226-desktop-session-isolation.md) | Isolate desktop session state | implemented | See `CHANGELOG.md` and the spec |
| [227](spec-227-authentication-form-and-session-storage.md) | Minimize authentication form state and report session file errors | implemented | See `CHANGELOG.md` and the spec |
| [228](spec-228-desktop-session-controller.md) | Desktop session controller | implemented | See `CHANGELOG.md` and the spec |
| [229](spec-229-search-request-lifecycle.md) | Search request lifecycle | implemented | See `CHANGELOG.md` and the spec |
| [230](spec-230-feature-owned-commands.md) | Feature-owned desktop commands | implemented | See `CHANGELOG.md` and the spec |
| [231](spec-231-borrowed-render-projections.md) | Borrowed rendering projections | implemented | See `CHANGELOG.md` and the spec |
| [232](spec-232-sidebar-rendering-responsibilities.md) | Sidebar rendering responsibilities | implemented | See `CHANGELOG.md` and the spec |
| [233](spec-233-settings-account-controllers.md) | Settings and account controllers | implemented | See `CHANGELOG.md` and the spec |
| [234](spec-234-design-token-compliance.md) | Design token compliance | implemented | See `CHANGELOG.md` and the spec |
| [235](spec-235-button-menu-components.md) | Button and menu components | implemented | See `CHANGELOG.md` and the spec |
| [236](spec-236-desktop-surfaces.md) | Shared desktop surfaces | implemented | See `CHANGELOG.md` and the spec |
| [237](spec-237-settings-forms.md) | Settings rows and form components | implemented | See `CHANGELOG.md` and the spec |
| [238](spec-238-navigation-page-tree-components.md) | Navigation and page tree components | implemented | See `CHANGELOG.md` and the spec |
| [239](spec-239-desktop-accessibility-regression.md) | Desktop interaction and accessibility regression | implemented | See `CHANGELOG.md` and the spec |
| [240](spec-240-application-error-handling.md) | Report desktop save errors | implemented | See `CHANGELOG.md` and the spec |
| [241](spec-241-persistence-and-preview-cost.md) | Bound routine desktop save and preview work | implemented | See `CHANGELOG.md` and the spec |
| [242](spec-242-server-persistence-coordinator.md) | Server persistence coordinator | implemented | See `CHANGELOG.md` and the spec |
| [243](spec-243-architecture-regression-checks.md) | Architecture regression checks | implemented | See `CHANGELOG.md` and the spec |
| [244](spec-244-localized-connection-status.md) | Localized desktop connection status | implemented | See `CHANGELOG.md` and the spec |
| [245](spec-245-documentation-performance-baseline.md) | Reconcile the review, architecture and performance baseline | implemented | See `CHANGELOG.md` and the spec |
| [246](spec-246-copy-on-write-persistence-snapshots.md) | Share immutable payloads between persistence snapshots | implemented | See `CHANGELOG.md` and the spec |
| [247](spec-247-interrupted-workspace-transition.md) | Recover an interrupted workspace transition | implemented | See `CHANGELOG.md` and the spec |
| [248](spec-248-acknowledged-desktop-shutdown.md) | Acknowledge desktop saves before closing | implemented | See `CHANGELOG.md` and the spec |
| [249](spec-249-desktop-save-recovery.md) | Show local save status and recover failed writes | implemented | See `CHANGELOG.md` and the spec |
| [250](spec-250-responsive-persistence-admission.md) | Keep desktop edit admission responsive | implemented | See `CHANGELOG.md` and the spec |
| [251](spec-251-asynchronous-member-directory.md) | Load the member directory asynchronously | implemented | See `CHANGELOG.md` and the spec |
| [252](spec-252-background-session-ownership.md) | Scope background results to their originating session | implemented | See `CHANGELOG.md` and the spec |
| [253](spec-253-desktop-catalog-ownership.md) | Own the local catalog in the desktop session layer | implemented | See `CHANGELOG.md` and the spec |
| [254](spec-254-shared-directory-loading-and-retry.md) | Distinguish directory loading, failure and empty results | implemented | See `CHANGELOG.md` and the spec |
| [255](spec-255-behavioral-architecture-checks.md) | Enforce editor policy through behavior | implemented | See `CHANGELOG.md` and the spec |
| [256](spec-256-shared-control-accessibility.md) | Shared tab and field accessibility contracts | implemented | See `CHANGELOG.md` and the spec |
| [257](spec-257-desktop-visual-regression-matrix.md) | Exercise a desktop visual regression matrix | implemented | See `CHANGELOG.md` and the spec |
| [258](spec-258-copy-on-write-mutation-benchmarks.md) | Measure copy-on-write mutation and retained memory | implemented | See `CHANGELOG.md` and the spec |
| [259](spec-259-cross-session-recovery-regressions.md) | Verify recovery across desktop session boundaries | implemented | See `CHANGELOG.md` and the spec |
| [260](spec-260-temporary-workspace-recovery.md) | Explicit temporary workspace recovery | implemented | See `CHANGELOG.md` and the spec |
| [261](spec-261-acknowledged-client-replacement.md) | Acknowledge saves before replacing the desktop client | implemented | See `CHANGELOG.md` and the spec |
| [262](spec-262-independent-catalog-retry.md) | Retry desktop catalog publication independently | implemented | See `CHANGELOG.md` and the spec |
| [263](spec-263-session-owned-save-status.md) | Scope save status to the desktop workspace session | implemented | See `CHANGELOG.md` and the spec |
| [264](spec-264-nonblocking-desktop-snapshot.md) | Acknowledge desktop snapshots without blocking the frame | implemented | See `CHANGELOG.md` and the spec |
| [265](spec-265-unified-save-transition.md) | Give pending saves one departure coordinator | implemented | See `CHANGELOG.md` and the spec |
| [266](spec-266-structural-save-and-close-regressions.md) | Bound close while structural storage is paused | implemented | See `CHANGELOG.md` and the spec |
| [267](spec-267-release-editing-history-baseline.md) | Measure editing and history in release builds | implemented | See `CHANGELOG.md` and the spec |
| [268](spec-268-incremental-block-snapshots.md) | Share unchanged blocks across page snapshots | implemented | See `CHANGELOG.md` and the spec |
| [269](spec-269-lazy-page-history.md) | Defer JSON encoding for page history | implemented | See `CHANGELOG.md` and the spec |
| [270](spec-270-collaborative-editing-workload.md) | Measure concurrent collaborative editing | implemented | See `CHANGELOG.md` and the spec |
| [271](spec-271-development-component-gallery.md) | Development-only desktop component gallery | implemented | See `CHANGELOG.md` and the spec |
| [272](spec-272-desktop-visual-accessibility-matrix.md) | Expand desktop visual and accessibility regression coverage | implemented | See `CHANGELOG.md` and the spec |
| [273](spec-273-security-privacy-assurance-register.md) | Register defensive security and privacy evidence | implemented | See `CHANGELOG.md` and the spec |
| [274](spec-274-cross-session-release-gate.md) | Require release durability and recovery checks | implemented | See `CHANGELOG.md` and the spec |
| [275](spec-275-nonblocking-workspace-import.md) | Import workspace content without blocking desktop frames | implemented | See `CHANGELOG.md` and the spec |
| [276](spec-276-nonblocking-catalog-transition.md) | Change local workspaces without blocking desktop frames | implemented | See `CHANGELOG.md` and the spec |
| [277](spec-277-asynchronous-catalog-publication.md) | Publish and retry the desktop catalog asynchronously | implemented | See `CHANGELOG.md` and the spec |
| [278](spec-278-delayed-workspace-operations.md) | Show delayed workspace operations without releasing storage | implemented | See `CHANGELOG.md` and the spec |
| [279](spec-279-worker-stop-recovery.md) | Recover after the workspace operation worker stops | implemented | See `CHANGELOG.md` and the spec |
| [280](spec-280-explicit-session-ownership.md) | Give desktop session handles explicit ownership states | implemented | See `CHANGELOG.md` and the spec |
| [281](spec-281-transition-coordination-extraction.md) | Extract transition coordination from its presentation | implemented | See `CHANGELOG.md` and the spec |
| [282](spec-282-history-encoding-errors.md) | Report history snapshot encoding errors explicitly | implemented | See `CHANGELOG.md` and the spec |
| [283](spec-283-import-result-reconciliation.md) | Reconcile acknowledged imports with the local projection | implemented | See `CHANGELOG.md` and the spec |
| [284](spec-284-recovery-localization-and-shared-controls.md) | Localize recovery operations and share recovery controls | implemented | See `CHANGELOG.md` and the spec |
| [285](spec-285-history-save-path-benchmark.md) | Measure retained history through real persistence adapters | implemented | See `CHANGELOG.md` and the spec |
| [286](spec-286-incremental-version-storage.md) | Store SQLite page versions incrementally | implemented | See `CHANGELOG.md` and the spec |
| [287](spec-287-websocket-collaboration-benchmark.md) | WebSocket collaboration benchmark | implemented | Two editors, up to 25 subscribers, resume and live allocation observation |
| [288](spec-288-platform-release-privacy-tests.md) | Exercise platform-specific session privacy in the release gate | implemented | See `CHANGELOG.md` and the spec |
| [289](spec-289-recovery-interaction-visual-matrix.md) | Expand the visual matrix to recovery and interaction flows | implemented | See `CHANGELOG.md` and the spec |
| [290](spec-290-review-and-performance-docs-consolidation.md) | Consolidate review history and performance results | implemented | See `CHANGELOG.md` and the spec |
| [291](spec-291-immutable-sqlite-history.md) | Immutable SQLite history revisions | implemented | Reject conflicting/duplicate revisions; preserve identical retries |
| [292](spec-292-transactional-sqlite-history-reads.md) | Transactional SQLite history reads | implemented | Metadata and history from one read transaction |
| [293](spec-293-collaboration-storage-contract.md) | Collaboration storage contract | implemented | Shared immutable history contract across JSON, SQLite and PostgreSQL |
| [294](spec-294-history-migration-and-rollback.md) | History migration and rollback | implemented | Preserve legacy history on conflict; verify rollback and reopen |
| [295](spec-295-history-save-scaling-benchmark.md) | History save scaling benchmark | implemented | SQLite save latency at four retained history sizes |
| [296](spec-296-sqlite-history-deltas.md) | SQLite history deltas | implemented | Apply verified deltas after commit; reconcile other connections |
| [297](spec-297-json-sqlite-save-comparison.md) | JSON/SQLite save comparison | implemented | Compare adapters with same retained-history fixture |
| [298](spec-298-departure-readiness-contract.md) | Departure readiness contract | implemented | One readiness interface for transitions |
| [299](spec-299-desktop-component-contracts.md) | Desktop component contracts | implemented | Layout, interaction, accessibility and localization contracts |
| [300](spec-300-desktop-visual-audit.md) | Desktop visual audit | implemented | Matrix audit and localized People role labels |
| [301](spec-301-workspace-switcher-identity.md) | Workspace switcher identity | implemented | Displayed workspace name and icon in switcher |
| [302](spec-302-desktop-keyboard-navigation.md) | Desktop keyboard navigation | implemented | Sidebar controls first in keyboard traversal; focus/tooltips |
| [303](spec-303-nested-page-actions.md) | Nested page actions | implemented | Parent actions stay open across nested submenus |
| [304](spec-304-workspace-icon-picker.md) | Workspace icon picker | implemented | Reuse emoji/upload picker for workspace creation/rename |
| [305](spec-305-project-agpl-license.md) | Project AGPL license | implemented | GNU AGPL v3 license and packaged releases |
| [306](spec-306-bundled-hunspell-dictionaries.md) | Bundled Hunspell dictionaries | implemented | 54 versioned dictionaries with licenses |
| [307](spec-307-linux-desktop-build.md) | Linux desktop build | implemented | Native Linux build and dictionary installation documented/verified |
| [308](spec-308-block-handle-actions.md) | Block handle actions | implemented | Block actions from drag handle or Ctrl+/ |
| [309](spec-309-external-store-container.md) | External store container | implemented | Optional Compose PostgreSQL/Redis configuration |
| [310](spec-310-first-run-connection-choice.md) | First-run connection choice | implemented | Local, anonymous or self-hosted first launch |
| [311](spec-311-image-blocks.md) | Image blocks | implemented | Drop and resize images in document blocks |
| [312](spec-312-image-actions-and-viewer.md) | Image actions and viewer | implemented | Captions, comments, crop, download, zoom and pan |
| [313](spec-313-native-image-drop.md) | Native image drop | implemented | Drop without pointer position |
| [314](spec-314-desktop-notifications.md) | Desktop notifications | implemented | Editor feedback notifications and retry actions |
| [315](spec-315-block-action-menu.md) | Block action menu | implemented | Searchable block actions, colors and full-row highlight |
| [316](spec-316-local-link-previews.md) | Local link previews | implemented | Workspace link previews; external addresses only |
| [317](spec-317-workspace-logout.md) | Workspace logout | implemented | Return to sign-in and revoke remote sessions in background |
| [318](spec-318-image-drop-placement.md) | Image drop placement | implemented | Preview drop boundaries and insertion slot |
| [319](spec-319-image-action-menu.md) | Image action menu | implemented | Search actions, discussions, move/delete image blocks |
| [320](spec-320-empty-block-range-selection.md) | Empty block range selection | implemented | Highlight empty blocks in drag selection and delete with Backspace |
| [321](spec-321-sign-in-popup-flow.md) | Sign-in popup flow | implemented | Sign-in popup after logout and self-hosted choice |
| [322](spec-322-deep-review-skill.md) | Deep code review skill | implemented | Standard review report format and skill |
| [323](spec-323-gitlab-quality-and-security.md) | Restore the GitLab quality and security jobs | implemented | See `CHANGELOG.md` and the spec |
| [324](spec-324-rustsec-dependency-maintenance.md) | Clear the remaining RustSec dependency warnings | implemented | Strict audit and dependency compatibility checks |
| [325](spec-325-current-toolchain-app-rename-and-prompt-visual-review.md) | Current Rust toolchain, app rename and prompt visual review | implemented | Rust 1.100.1, `IonOfNotesApp` and documentation cleanup |
| [326](spec-326-upstream-yrs-with-audited-advisory-ignore.md) | Return Yrs to crates.io with a tracked advisory exception | implemented | Upstream Yrs, no vendor patch, documented RUSTSEC-2026-0215 ignore |
| [327](spec-327-upstream-accesskit-with-tracked-exceptions.md) | Return AccessKit Unix adapter to crates.io with tracked exceptions | implemented | Upstream accesskit_unix, no nexaccess fork/notices |
| [328](spec-328-sdd-workflow-skill.md) | Add the project SDD workflow skill | implemented | End-to-end spec, implementation and commit workflow |
| [329](spec-329-deliberate-typing-debounce-and-bounded-pending-writes.md) | Bound typing debounce and pending persistence writes | implemented | 1 s idle debounce, 5 s max hold and fresh retry window |
| [330](spec-330-restore-spellcheck-with-bundled-dictionaries.md) | Restore spellcheck defaults and packaged dictionary lookup | implemented | Locale bundled default, migration and executable vendor root |
| [331](spec-331-alphabetical-spellcheck-dictionary-lists.md) | Sort spellcheck dictionary lists alphabetically | implemented | Bundled catalog and custom entries sorted by display name |
| [332](spec-332-consistent-pill-primary-action-buttons.md) | Standardize primary action buttons on pill geometry | implemented | One shared primary pill style and helper |
| [333](spec-333-sidebar-settings-column-gap.md) | Add gap between sidebar tab list and preview | implemented | Named settings column gap with preserved inner spacing |
| [334](spec-334-dirty-gated-sidebar-actions-and-button-groups.md) | Gate sidebar preset actions on dirty drafts and share button groups | implemented | Dirty-aware Save/Cancel and consistent group gap/height |
| [335](spec-335-people-role-dropdown-and-dropdown-sections.md) | Use shared dropdown style for People roles and add dropdown sections | implemented | Muted section captions and optional trailing separators |
| [336](spec-336-preset-editor-row-alignment.md) | Align preset name, classification and icon picker in one group row | implemented | Side-by-side preset controls with shared group height |
| [337](spec-337-hide-already-added-sidebar-sections.md) | Hide already-added sections from Add section menu | implemented | Active-tab filtering and duplicate guard |
| [338](spec-338-translate-sidebar-menu-and-new-terms.md) | Translate sidebar menu and newly surfaced terms | implemented | Missing en/pt-BR/eo keys and localized sidebar menu labels |
| [339](spec-339-spelling-marks-inside-text-clip.md) | Keep spelling marks visible inside the text clip | implemented | Underlines painted inside the row bounds |
| [340](spec-340-five-second-save-debounce-and-close-flush.md) | Five-second save debounce and immediate close flush | implemented | 5 s quiet period and forced save on close |
| [341](spec-341-partially-rounded-action-buttons.md) | Partially rounded action buttons | implemented | Shared 8 px action radius; pill ends remain for tabs |
| [342](spec-342-image-limit-five-megabytes.md) | Five-megabyte image limit instead of pixel limit | implemented | 5 MB source cap with post-decode scaling to target side |
| [343](spec-343-vertically-aligned-checkbox-rows.md) | Vertically aligned shared checkbox rows | implemented | Shared centered checkbox control across settings and onboarding |
| [344](spec-344-detailed-select-options-inside-buttons.md) | Detailed select options inside the shared option button | implemented | Title, description and check mark in one clickable menu row |
| [345](spec-345-sidebar-preset-settings-layout-and-shortcut-actions.md) | Sidebar preset settings layout, row buttons and shortcut creation | implemented | Narrow preview, persistent copy header, full-row buttons, compact menu and non-navigating New page shortcut |
| [346](spec-346-webp-one-bit-png-and-sanitized-svg-media-pipeline.md) | Standardized media pipeline: WebP, 1-bit PNG and sanitized SVG | implemented | WebP 90% normalization, lossless 1-bit PNG, sanitized SVG and standardized names |
| [347](spec-347-generic-email-transport-and-smtp.md) | Generic email transport port and authenticated SMTP delivery | implemented | Transport port, Resend adapter migration, SMTP submission |
| [348](spec-348-email-verification-and-password-reset.md) | Email verification and self-service password reset | implemented | Single-use email tokens, anti-enumeration, session revocation |
| [349](spec-349-shared-media-validation-and-upload-endpoint.md) | Shared server media validation and authenticated upload endpoint | implemented | Core media rules, 5 MB upload endpoint, quota |
| [350](spec-350-browser-app-media-upload.md) | Browser `/app` media upload integration | implemented | DOM upload control using the shared endpoint |
| [351](spec-351-video-media-policy-and-validation.md) | Video media policy, validation, naming and storage | implemented | Formats/limit, sniffing, blob reference storage |
| [352](spec-352-video-playback-and-transcoding.md) | Video playback, viewer integration and transcoding decision | implemented | ADR-021; range streaming and playback path |
| [353](spec-353-web-ui-strategy-and-shared-dom-surface.md) | Web UI strategy: shared DOM client and ADR-020 | implemented | Enforce DOM `/app` over shared contracts, no egui-WASM |
| [354](spec-354-invite-message-delivery.md) | Invite message end-to-end or removal | implemented | Wire `MemberDraft.message` delivery safely or remove field |
| [355](spec-355-workspace-deletion-danger-zone.md) | Workspace deletion danger-zone flow | implemented | Typed confirmation, local catalog/storage deletion |
| [356](spec-356-page-move-to.md) | Real page "Move to" action | implemented | Reparent with destination authorization and cycle checks |
| [357](spec-357-placeholder-surface-disposition.md) | Placeholder surface disposition | implemented | Wire real actions, remove dead "soon" entries |
| [358](spec-358-custom-workspace-templates-and-search.md) | Custom workspace templates and template search | implemented | Persisted template entity, CRUD, search |
| [359](spec-359-filtered-list-pagination-cursors.md) | Filtered list pagination and cursor semantics | implemented | Filtered `has_more`, cursor query binding |
| [360](spec-360-local-mode-sharing-flow.md) | Local-mode sharing flow consistency | implemented | Route sharing through client/actor boundary or disable clearly |
| [361](spec-361-android-eframe-build-spike.md) | Android build spike with eframe/egui on the NDK | implemented | NativeActivity tablet target, arm64+x86_64 debug APKs verified, emulator smoke pending |
| [362](spec-362-os-credential-store-integration.md) | OS credential store integration for remembered sessions | implemented | Platform credential stores with hardened file fallback |
| [363](spec-363-webhook-egress-allowlist.md) | Webhook egress allowlist hardening | implemented | Operator allowlist plus existing SSRF rejection |
| [364](spec-364-postgresql-and-redis-connection-pools.md) | Connection pooling for PostgreSQL and Redis adapters | implemented | Bounded pools, timeouts, concurrency tests |
| [365](spec-365-versioned-schema-migrations-and-adapter-ci.md) | Versioned schema migrations and adapter CI matrix | implemented | SQLite/PostgreSQL migrations, Docker CI services |
| [366](spec-366-postgresql-incremental-history.md) | PostgreSQL incremental page history parity | implemented | Normalized version rows, migration, prune |
| [367](spec-367-release-readiness-and-backup-rehearsal.md) | Release readiness and backup/restore rehearsal automation | implemented | Preflight checks and executable restore rehearsal |
| [368](spec-368-multi-process-crash-recovery.md) | Multi-process crash recovery and concurrent writer suite | implemented | Child-process crash/kill durability tests |
| [369](spec-369-scheduled-performance-benchmarks.md) | Scheduled performance benchmarks with artifacts and regression tracking | implemented | Periodic job, JSON artifacts, thresholds |
| [370](spec-370-incremental-json-history.md) | Incremental JSON history persistence | implemented | Per-version incremental JSON layout and migration |
| [371](spec-371-awareness-deltas-and-coalescing.md) | Awareness deltas and coalesced updates | implemented | Delta protocol and coalesced cursor broadcasts |
| [372](spec-372-deep-snapshot-publication.md) | Snapshot publication without deep workspace/collaboration clone | implemented | Measured publication sharing via CoW |
| [373](spec-373-per-workspace-write-coordination.md) | Per-workspace write coordination and mutex reduction | implemented | Measured baseline; snapshot reuse and keep-mutex decision |
| [374](spec-374-extract-auth-and-webhook-services.md) | Extract AuthService and WebhookService from WorkspaceServer | implemented | Behavior-preserving service extraction |
| [375](spec-375-domain-events-remaining-families.md) | Route remaining mutation families through DomainEvent | implemented | Page move/properties and database lifecycle event coverage |
| [376](spec-376-dto-domain-separation.md) | DTO/domain separation for page, database, view, file and user | implemented | User DTO family moved to model/dto with stable re-exports |
| [377](spec-377-narrow-render-view-models.md) | Narrow renderer view models for sidebar, content and chrome | implemented | Chrome, sidebar and content narrow view structs |
| [378](spec-378-remove-legacy-serve-once-parser.md) | Remove the legacy serve_once HTTP/1.1 parser | implemented | `serve_once` removed; Axum serves listeners; parser helpers retained as test support |
| [379](spec-379-documentation-status-reconciliation.md) | Documentation status reconciliation | implemented | Fix stale ranges, counts, backlog and statuses |
| [380](spec-380-concurrent-sqlite-initialization.md) | Concurrent SQLite initialization | implemented | Bounded WAL setup and cross-process migration coordination |
| [381](spec-381-complete-workspace-backup.md) | Complete SQLite workspace backup | implemented | Offline database and upload bundle |
| [382](spec-382-application-aware-restore.md) | Application-aware SQLite restore | implemented | Verify schema and workspace records before publication |
| [383](spec-383-docker-disaster-recovery.md) | Docker disaster-recovery rehearsal | implemented | Recover independent storage and check authenticated media after restart |
| [384](spec-384-credential-migration-recovery.md) | Credential migration and recovery | implemented | Read-only resolution, atomic private updates and observable partial failure |
| [385](spec-385-asynchronous-media-operations.md) | Asynchronous desktop media operations | implemented | Background transfers and page/session ownership |
| [386](spec-386-typed-binary-media-client.md) | Typed binary media client | implemented | Shared typed read contract for local and HTTP video |
| [387](spec-387-authoritative-video-upload-metadata.md) | Authoritative video upload metadata | implemented | Reconcile the persisted server record after upload |
| [388](spec-388-private-media-staging.md) | Private temporary media lifecycle | implemented | Profile-private staging and bounded startup cleanup |
| [389](spec-389-shared-localized-video-viewer.md) | Shared and localized video viewer | implemented | Borrowed rows, shared floating components and localized media feedback |
| [390](spec-390-media-interaction-and-session-transition-tests.md) | Media interaction and session-transition tests | implemented | Remote completion isolation, staging cleanup and localized message regressions |
| [391](spec-391-benchmark-comparison-completeness.md) | Benchmark artifact completeness and compatibility | implemented | Structured coverage, compatibility and latency comparison |
| [392](spec-392-tail-latency-and-lock-duration-measurements.md) | Tail latency and lock-duration measurements | implemented | Correlated request, wait and hold reports across operation scenarios |
| [393](spec-393-behavioral-client-ui-boundaries.md) | Behavioral client and UI boundaries | implemented | Detached remote helpers at the composition root and boundary regressions |
| [394](spec-394-contextual-application-errors.md) | Contextual application error reporting | implemented | Backup/restore error phases and categories plus staging phase errors |
| [395](spec-395-documentation-consistency.md) | Specification and architecture documentation consistency | implemented | Complete spec index, readiness vocabulary and docs drift regression |
| [396](spec-396-android-emulator-smoke.md) | Automated Android emulator launch and smoke test | implemented | Headless emulator smoke script with logcat, screenshot and JSON evidence; runtime pending system image |
| [397](spec-397-android-lifecycle-recovery.md) | Android lifecycle and persistence recovery | implemented | Lifecycle flush policy and profile reopen/corruption recovery regressions |
| [398](spec-398-platform-capabilities.md) | Platform capabilities and native integration | implemented | Shared capability matrix and capability-guarded native adapters |
| [399](spec-399-android-touch-keyboard-accessibility-density.md) | Android touch, keyboard, accessibility and density verification | implemented | Tablet density visual matrix, named accessibility actions and shortcut check |
| [400](spec-400-android-release-readiness.md) | Android release readiness matrix | implemented | Level-by-level matrix with honest pending runtime/device gates |
| [401](spec-401-supported-deployment-modes.md) | Supported deployment modes and prerequisites | implemented | Local, single-node and multi-node configuration validation and fail-closed startup |
| [402](spec-402-authoritative-revision-coordination.md) | Authoritative workspace revision coordination | implemented | Timed workspace leases, monotonic revisions, shared-store reload and concurrent write serialization |
| [403](spec-403-shared-content-storage.md) | Shared content-storage adapter | implemented | Workspace-scoped content port with local and shared in-memory adapters |
| [404](spec-404-cross-instance-realtime-distribution.md) | Cross-instance realtime distribution | implemented | Sequenced event bus with bounded resume, presence expiry and local hub bridge |
| [405](spec-405-persistent-worker-ownership.md) | Persistent worker ownership and recovery | implemented | Expiring generation-fenced worker leases with stale-result fencing |
| [406](spec-406-cross-instance-auth-consistency.md) | Cross-instance authorization and session consistency | implemented | Shared session/access reload and auth invalidation events across nodes |
| [407](spec-407-two-node-integration-harness.md) | Two-node integration and interruption harness | implemented | HTTP/WebSocket reconnect, shared media and node interruption regressions |
| [408](spec-408-multi-node-operations.md) | Multi-node operational documentation and recovery | implemented | Operations/recovery guide with honest pending external runtime/operational gates |
| [409](spec-409-container-upload-persistence.md) | Persist uploads under the container data root | implemented | Image/Compose /data root, startup/readiness upload validation and persistence smoke |
| [410](spec-410-production-backup-and-compose-rehearsal.md) | Complete production backup profile and Compose recovery rehearsal | implemented | Complete media bundle backup profile and Compose-rendered recovery rehearsal |
| [411](spec-411-real-sized-video-upload-limits.md) | Real-sized media upload limits and binary request pipeline | implemented | Binary routes bypass JSON limits with shared 50 MiB video / 5 MB media limits |
| [412](spec-412-local-video-playback-session-identity.md) | Safe local video playback session identity | implemented | Unified UUID session IDs, removed playback expect and added fresh local Play regression |
| [413](spec-413-cluster-fail-closed-crdt.md) | Fail-closed cluster state, events and CRDT consistency | implemented | Fail-closed shared reload/events, WS CRDT lease, remote CRDT apply and reset Resync |
| [414](spec-414-deployment-adapter-validation.md) | Deployment validation tied to actual adapter selection | implemented | Pure backend resolver validates mode, compiled features and conflicting arguments; serve uses only resolved adapters |
| [415](spec-415-deterministic-close-flush-test.md) | Deterministic close-flush regression | implemented | Injected store/catalog channels replace wall-clock deadline in the close-flush test |
| [416](spec-416-page-scoped-image-assets.md) | Page-scoped image asset authorization | implemented | Assets carry owning page; projections and media GET enforce page read access; legacy assets owner-only |
| [417](spec-417-credential-fallback-honesty.md) | Honest credential fallback and temporary sweep | implemented | Write outcomes distinguish native/fallback/disabled; migration only completes on native write; stale temp files swept |
| [418](spec-418-async-account-mutations-boundary.md) | Asynchronous remote account mutations and semantic boundary checks | implemented | Background password/reset/registration jobs with session ownership; UI transport generics removed; semantic guard added |
| [419](spec-419-environment-aware-benchmarks.md) | Environment-aware benchmark comparison and bytes regression | implemented | Environment approvals, bytes budgets, real-commit baseline and matching-ubuntu-24.04 CI baseline |
| [420](spec-420-architecture-documentation-inventory.md) | Architecture and documentation inventory consistency | implemented | Full AGENTS module tree, canonical work status, dynamic ADR range and Android capability parity tests |
| [421](spec-421-bundle-publication-hardening.md) | Hardened workspace bundle publication and authenticity boundary | implemented | Synced COMMITTED marker validation, private Unix/Windows permissions and integrity-only docs |
| [422](spec-422-ordered-cluster-publication-retry.md) | Ordered cluster publication retry | implemented | Retain the entire unpublished suffix and preserve arrival order |
| [423](spec-423-cluster-event-acknowledgment.md) | Acknowledge applied cluster events | implemented | Keep failed effects retryable and preserve the applied prefix |
| [424](spec-424-cluster-reset-recovery.md) | Resume interrupted cluster reset recovery | implemented | Retain pending resets until authoritative reload and realtime resync |
| [425](spec-425-concurrent-writer-coordination.md) | Coordinate concurrent SQLite writer smoke tests | implemented | Deterministic writer rounds, child diagnostics and crash recovery assertions |
| [426](spec-426-bounded-cluster-event-catch-up.md) | Report bounded cluster catch-up progress | implemented | Report applied and observed sequences and require current projections |
| [427](spec-427-authoritative-cluster-revision.md) | Make committed document revision authoritative | implemented | Synchronous atomic document acceptance with recoverable revision mirroring |
| [428](spec-428-durable-cluster-publication.md) | Persist recoverable cluster publication work | implemented | Store ordered publication records with document changes and drain them after restart |
| [429](spec-429-cluster-mutation-reconciliation.md) | Reconcile uncertain cluster mutation outcomes | implemented | Recover accepted keyed writes and deduplicate repeated CRDT updates |
| [430](spec-430-cluster-coordination-services.md) | Separate cluster coordination responsibilities | implemented | Dedicated delivery, consumption and reset modules with a server integration |
| [431](spec-431-typed-cluster-recovery-failures.md) | Classify cluster failures by recovery action | implemented | Preserve failure causes and recover an invalid event through an explicit resync |
| [432](spec-432-incremental-locale-catalogs.md) | Track incremental locale catalogs | implemented | Rebuild embedded translations after a catalog-only edit |
| [433](spec-433-native-video-viewer-capture.md) | Capture the native video dialog | implemented | Run the localized desktop visual matrix against a seeded video |
| [434](spec-434-android-editor-runtime.md) | Verify the Android editor on an emulator | implemented | OpenGL ES rendering, touch, keyboard, restart and live display changes |
| [435](spec-435-document-touch-scrolling.md) | Preserve document scrolling on touch screens | implemented | Keep finger swipes out of mouse-driven cross-block selection |
| [436](spec-436-android-network-runtime.md) | Verify Android sign-in and reconnection | implemented | Active bearer for realtime workspace lookup; emulator login and peer edit after server restart |
| [437](spec-437-crdt-seed-generation.md) | Fresh CRDT seed generation after resets | implemented | Generation-scoped seed identity and replacement ops converge stale state vectors |
| [438](spec-438-cluster-collaboration-writes.md) | Cluster-safe collaboration document writes | implemented | Unified candidate collab transaction, auth-only account deletion and cross-node revocation events |
| [439](spec-439-cluster-websocket-authorization.md) | Authorize WebSocket CRDT operations after shared reload | implemented | Lease-protected reload precedes WS CRDT authorization and token sync |
| [440](spec-440-pre-auth-upload-buffering.md) | Bound binary upload buffering before authentication | implemented | Pre-body binary upload preflight, single-charge budget reuse and borrowed video validation |
| [441](spec-441-local-desktop-backend-choice.md) | Honest local-desktop database backend resolution | implemented | Explicit local backend paths enforced; legacy/default selection preserved |
| [442](spec-442-settings-localization.md) | Localize Account and Notifications settings | implemented | All settings copy uses ui_text with en/pt-BR/eo keys and literal guard |
| [443](spec-443-eighth-review-ledger.md) | Record the eighth- and ninth-review ledgers | implemented | R8/R9 ledgers, derived docs checks and latest implemented status through 443 |
| [444](spec-444-crdt-unicode-offsets.md) | Use UTF-8 byte offsets at Yrs text boundaries | implemented | Reseed and desktop edits convert character offsets to UTF-8 bytes with Unicode convergence tests |
| [445](spec-445-cluster-change-replay-order.md) | Order cluster Change and CrdtUpdate replay | implemented | Exact generation replacement updates in Change events and separate lazy/generation client ids |
| [446](spec-446-websocket-crdt-capability.md) | Gate WebSocket CRDT updates by capability | implemented | UpdateContent/ReadContent gates before WebSocket CRDT page access with Guest/Member regressions |
| [447](spec-447-cluster-background-writers.md) | Coordinate background collaboration writers across nodes | implemented | Workspace-guarded background writes, fenced digest/push workers and auth cleanup ordering |
| [448](spec-448-settings-switch-accessibility.md) | Localize Settings switch accessibility labels | implemented | Localized switch WidgetInfo labels and single-boundary setting_row copy |
| [449](spec-449-tenth-review-ledger.md) | Record the tenth-review ledger and current status | implemented | R10 ledger, latest status through 449 and derived docs checks |
| [450](spec-450-remote-missing-reseed-fallback.md) | Preserve peer history when a remote change has no reseed update | implemented | Local history-preserving fallback for remote pages without carried reseed updates |
| [451](spec-451-deterministic-cluster-reset-reseed.md) | Deterministic independent cluster reset reseeds | implemented | Sorted map deletes, history-fingerprinted generation ids and two-node reset convergence tests |
| [452](spec-452-websocket-capability-refresh.md) | Refresh WebSocket capabilities after role changes | implemented | Existing sockets refresh connections before dispatch/visibility with demotion regression |
| [453](spec-453-webhook-retry-nested-lease.md) | Avoid nested workspace lease on webhook retry endpoint | implemented | Route uses local retry under request lease with clustered HTTP persistence regression |
| [454](spec-454-orphan-auth-account-recovery.md) | Recover from auth deletion failure during membership removal | implemented | Invite/register reconcile orphan auth accounts with old-session cleanup |
| [455](spec-455-eleventh-review-ledger.md) | Record the eleventh-review ledger and current status | implemented | R11 ledger, latest status through 455 and derived docs checks |
| [456](spec-456-documentation-audit.md) | Documentation audit and review traceability | implemented | Reconcile guides and R8/R12 findings without changing runtime behavior |
| [457](spec-457-batch-delivery.md) | Batch delivery | implemented | One verified local commit per fix or feature, then continue |
| [458](spec-458-foundation-skills.md) | Portable Rust project foundations | implemented | Reusable skills, phase A |
| [459](spec-459-product-skills.md) | Product, clean-room, UI and game workflows | implemented | Reusable skills, phase B |
| [460](spec-460-assurance-skills.md) | Performance and release assurance | implemented | Reusable skills, phase C |
| [461](spec-461-authoritative-collaborative-generations.md) | Authoritative collaborative document generations | implemented | Shared persisted Yrs document state with atomic cluster commits; ADR-025 and missing-origin replay/persistence regressions |
| [462](spec-462-webhook-retry-persistence-outcomes.md) | Report webhook retry persistence outcomes | implemented | Typed retry outcome, explicit 503 failure/unconfirmed responses and durable acknowledgment reconciliation |
| [463](spec-463-recoverable-membership-accounts.md) | Recoverable membership and account reassignment | implemented | Durable MembershipRecovery records, idempotent cross-store reconciliation and restart regressions |
| [464](spec-464-immutable-account-and-departure.md) | Immutable account submissions and departure ownership | implemented | Submitted password owns reconnect, busy controls are disabled, sensitive drafts clear and close waits for pending account operations |
| [465](spec-465-bounded-video-range-reads.md) | Bounded video range reads outside the server lock | implemented | Immutable authorized media descriptor, bounded ContentStore range reads and byte-count/lock-release fixture |
| [466](spec-466-recovery-outcomes-and-generation-benchmarks.md) | Recovery outcomes, metrics and generation benchmarks | implemented | Typed ReseedOutcome decisions, Prometheus recovery metrics and measured CRDT generation matrix |
| [467](spec-467-review-ledger-and-operational-reassessment.md) | Review ledger completeness and operational reassessment | implemented | Distinct historical IDs, dedicated spec columns, automated ledger checks and R8-10/R8-12 reassessment |
| [468](spec-468-account-operation-controller-and-settings-localization.md) | Account operation controller and pending-state localization | implemented | Single lifecycle controller with narrow view, accessible pending status and localized server settings |
| [469](spec-469-media-range-benchmark.md) | Media range seeking, allocation and contention measurements | implemented | Opt-in 50 MiB range matrix with byte-count assertions and recorded measurements |
| [470](spec-470-independent-multi-node-verification-plan.md) | Independent multi-node operational verification plan | implemented | Prerequisites, scenario matrix, evidence and honest pending readiness gates |
| [471](spec-471-external-smoke-and-operational-verification.md) | External-image command override and operational smoke verification | implemented | External compose/smoke command override plus recorded PostgreSQL/Redis, Docker recovery and Android emulator evidence |
| [472](spec-472-production-shared-cluster-adapters.md) | Production shared PostgreSQL adapters and multi-node wiring | implemented | PostgreSQL schema v6 shared leases/workers/events/content adapters, startup wiring/readiness, pool timeout/validation and async handler store boundary |
| [473](spec-473-independent-multi-node-container-rehearsal.md) | Independent multi-node container rehearsal and readiness evidence | implemented | `scripts/smoke-multi-node.ps1` passes startup validation, cross-node auth/pages/CRDT/media, backup/restore, outages and rolling replacement |
| [474](spec-474-rolling-migration-rehearsal.md) | Backward-compatible schema v7 and N→N+1 rolling migration rehearsal | implemented | v7 content size trigger/fallback, PostgreSQL compatibility test and mixed-version v6→v7 container rehearsal |
| [475](spec-475-durable-postgres-write-fencing.md) | Durable PostgreSQL workspace write fencing | implemented | Lease token and expected revisions validated inside accepting transaction; stale writers rejected and concurrency regressions pass |
| [476](spec-476-consistent-postgres-snapshots.md) | Consistent PostgreSQL snapshots | implemented | Repeatable-read workspace/collab reads and combined `ClusterSnapshot`; blocked-reader test proves one committed state |
| [477](spec-477-worker-generations.md) | Preserve worker ownership generations | implemented | Released rows retain generations; delayed release/renew cannot affect newer ownership |
| [478](spec-478-lease-deadlines-and-database-time.md) | Bounded lease deadlines and database time | implemented | Pooled checkout/advisory-lock deadline enforcement and PostgreSQL clock expiry checks |
| [479](spec-479-concurrent-cluster-initialization.md) | Concurrent-safe cluster initialization | implemented | Advisory-locked transactional snapshot initialization converges concurrent starters on one identity |
| [480](spec-480-subscription-reset-semantics.md) | Explicit cluster subscription resets | implemented | Typed `ClusterSubscriptionEvent::ResetRequired` on retained-history gaps |
| [481](spec-481-durable-publication-identities.md) | Durable publication identities | implemented | Schema v8 identity table deduplicates publication retries after event retention eviction |
| [482](spec-482-required-external-integration-gates.md) | Required external integration gates | implemented | Explicit skip or failure when REQUIRE flags lack PostgreSQL/Redis configuration; CI/smoke wiring guarded |
| [483](spec-483-incremental-postgres-pages.md) | Incremental PostgreSQL page and block writes | implemented | Only changed page/block rows upserted or deleted; unchanged timestamps verified |
| [484](spec-484-distributed-correctness-skill-and-ledger.md) | Distributed correctness skill, study guide and thirteenth-review ledger | implemented | New portable skill, deep-review rule, study-guide chapter and complete R13 ledger |
| [485](spec-485-legacy-publication-identity-recovery.md) | Recover legacy and mixed-version PostgreSQL publication identities | implemented | Schema v9 backfill + runtime discovery; server request recovery and evicted-event policy tests |
| [486](spec-486-coherent-startup-snapshots.md) | Coherent startup snapshots during active PostgreSQL mutations | implemented | Two-phase seed lock + fresh repeatable-read startup read; blocked-writer active-mutation test |
| [487](spec-487-atomic-same-lease-revisions.md) | Serialize expected-revision checks within one PostgreSQL lease | implemented | Workspace/collab revision rows locked in order; conflicting workspace and collaboration-only writes reject the loser |
| [488](spec-488-lease-expiry-after-lock.md) | Evaluate workspace lease expiry after row-lock waits | implemented | Post-lock database time used for expiry; held-row contention returns a usable lease |
| [489](spec-489-worker-expiry-after-lock.md) | Evaluate PostgreSQL worker ownership times after row-lock waits | implemented | Claim/renew lock row then read DB clock; blocked renewal returns None and claim returns valid fresh lease |
| [490](spec-490-acquisition-deadline-bounds.md) | Bound all PostgreSQL lease acquisition stages by caller deadline | implemented | Deadline-aware pool factory, transaction lock/statement timeouts mapped to TimedOut, bounded cleanup; row-lock timeout test |
| [491](spec-491-deterministic-remote-departure-clock.md) | Deterministic remote departure clock and pending-reason diagnostics | implemented | Explicit test clock, near/past-deadline and repeated close/disconnect tests, DeparturePendingReason diagnostics |
| [492](spec-492-deterministic-subscription-reset-tests.md) | Deterministic PostgreSQL subscription reset tests | implemented | Explicit-cursor subscribe_from, gapped reset/resume and current-cursor no-reset tests; shared adapter reset regression made race-free |
| [493](spec-493-scoped-postgres-cluster-writes.md) | Scoped PostgreSQL cluster persistence for ordinary page/block edits | implemented | ClusterWriteScope page/block paths update only affected rows; timestamp-preservation test |
| [494](spec-494-publication-identity-retention.md) | Bounded publication identity retention and pending protection | implemented | Schema v10 timestamps, pending-aware PostgreSQL pruning, in-memory time/count bounds, ADR-026 |
| [495](spec-495-postgres-amplification-benchmarks.md) | PostgreSQL write/read/allocation amplification benchmark matrix | implemented | Opt-in matrix with WAL, heap, scans, rows, allocation and latency; small/typical/large results recorded |
| [496](spec-496-rolling-migration-labels-and-publication-recovery.md) | Dynamic rolling-migration labels and pending-publication rehearsal | implemented | Source-derived schema labels/artifacts, legacy and late publication recovery scenarios through HTTP, deployment guards |
| [497](spec-497-distributed-skill-fourteenth-lessons.md) | Extend distributed-correctness and review skills with fourteenth lessons | implemented | Combined-guarantee, blocking-time, migration and deterministic-test guidance; skill checker passes |
| [498](spec-498-fourteenth-review-ledger-and-docs.md) | Fourteenth-review ledger, documentation reconciliation and evidence labels | implemented | R14-01..R14-12 ledger with spec links, schema v10/benchmark/retention docs, automated docs checks |
| [499](spec-499-structural-page-diff-persistence.md) | Structural page-diff persistence for PostgreSQL cluster writes | implemented | COW WorkspaceChanges, server durable baseline, Pages scope with removals; model, store, HTTP server and benchmark tests |
| [500](spec-500-postgres-persistence-followups.md) | PostgreSQL persistence follow-ups: history hashing, identity sweep, interleaving fixtures and adapter modules | implemented | Schema v11 snapshot SHA-256 caching, proactive retention sweep, shared DB lock fixture, CRDT hydration benchmark, store/cluster module split |
| [501](spec-501-blocked-write-rolling-rehearsal.md) | Rolling replacement with an actively blocked old-schema write | implemented | Backed row-lock blocker + concurrent PATCH job, replace node, rollback/title assertion, deployment guard |
| [502](spec-502-postgres-followup-verification.md) | PostgreSQL follow-up verification, benchmark closure and documentation reconciliation | implemented | Final benchmark/rehearsal evidence, schema v11/module-map/ledger reconciliation, docs guards |
| [503](spec-503-postgres-bulk-snapshot-staging.md) | PostgreSQL bulk snapshot staging and byte-compatible block projections | implemented | COPY staging + server-side row diff, borrowed block JSON projection, batched block upserts, benchmark fixture construction fix |
| [504](spec-504-crdt-delta-replacement.md) | CRDT authoritative replacement delta encoding and corrected benchmark fixture | implemented | Delta-only title/text/structure/property/row replacement, bounded state growth regression, corrected CRDT matrix dimensions/numbers |
| [505](spec-505-usable-workspace-lease-lifetime.md) | Usable workspace lease lifetime after delayed ownership writes | implemented | Expiry computed in INSERT/UPDATE, post-commit lifetime validation with cleanup/retry, delayed insert/update/deadline/token tests |
| [506](spec-506-usable-worker-ownership.md) | Usable worker ownership after delayed claim or renewal writes | implemented | Execution-time expiry in claim INSERT/UPDATE, renewal expiry guard, post-commit validation, delayed claim/takeover/renewal tests |
| [507](spec-507-publication-identity-timestamps.md) | Compatible publication identity timestamps and zero repair | implemented | Schema v12 execution-time default/zero repair, old-writer insert retention regression, pending protection |
| [508](spec-508-late-legacy-publication-identity.md) | Preserve late legacy publication identities across event eviction | implemented | Schema v13 event-insert trigger registering identities, pending sequence survives eviction, legacy migration tests updated |
| [509](spec-509-event-cursor-ahead-recovery.md) | Explicit recovery for event cursors ahead of authoritative history | implemented | Ahead-cursor reset in PostgreSQL/in-memory resume, subscription reset+delivery, Ahead progress classification |
| [510](spec-510-clustered-request-benchmark.md) | Complete clustered request-path benchmark matrix | implemented | Opt-in REST sequential/alternating/read and CRDT request latency/allocation matrix with baseline evidence |
| [511](spec-511-revision-aware-projection-reuse.md) | Revision-aware coherent cluster projection reuse | implemented | Lightweight revision/markers, cached coherent projection reuse across requests/reads/events/writes, snapshot-load accounting and benchmark improvement |
| [512](spec-512-retention-index-batched-cleanup.md) | Retention-oriented publication identity index and batched cleanup | implemented | Schema v14 composite retention index, batched pending-safe prune loop, 1,500-row cleanup/plan regression |
| [513](spec-513-copy-staging-tradeoff.md) | Investigate PostgreSQL COPY staging allocation/duration trade-off | implemented | Stage/upsert/delete timing breakdown, dominant block serialization+COPY finding, keep allocation improvement and future binary/cached serialization direction |
| [514](spec-514-crdt-long-lived-workloads.md) | CRDT long-lived workload measurements | implemented | Repeated edit/replace, returning-client, four-client, nested/property and deleted-history benchmark with convergence assertions |
| [515](spec-515-subscription-init-error.md) | Explicit subscription initialization failure propagation | implemented | Propagate latest_seq lookup failure from subscribe, recovery regression after table restore |
| [516](spec-516-shared-ownership-contract.md) | Shared PostgreSQL ownership-window validity contract | implemented | LeaseWindow/validate_returned_ownership shared by workspace/worker lease checks, module map updated |
| [517](spec-517-serialization-equivalence.md) | Exhaustive borrowed storage serialization equivalence coverage | implemented | All block kinds/optional fields/rich text/image/color/reaction JSON byte-comparison with model serialization and reload round-trip |
| [518](spec-518-mixed-version-publication-rehearsal.md) | Mixed-version interrupted publication retention rehearsal | implemented | Independent connections: old-writer interrupted pending publication, trigger identity eviction survival, retry/restart original sequence |
| [519](spec-519-contention-deadline-matrix.md) | Controlled contention and delayed-write regression matrix | implemented | Timed-out workspace acquisition preserves released/active rows and token; consolidated delayed ownership/retention regression matrix |
| [520](spec-520-fifteenth-review-ledger-and-docs.md) | Fifteenth-review ledger, stable current open findings and schema v14 documentation | implemented | R15 ledger/current open findings anchor, schema v14 docs, benchmark reconciliation, migration repair test update |
| [521](spec-521-skills-fifteenth-lessons.md) | Extend correctness, performance and review skills with fifteenth lessons | implemented | Ownership-final-write, old-writer default/trigger, mixed-version retention, both-direction cursor, measurement-level and fixture-validation references |
| [522](spec-522-study-guide-fifteenth-lessons.md) | Technical study guide chapter on ownership timing, schema defaults and end-to-end measurement | implemented | Fifteenth-review teaching chapter and file map pointers |
| [523](spec-523-compatibility-and-verification-windows.md) | Mixed-version compatibility windows and verification boundaries | implemented | Explicit v8/v9/v14 writer compatibility, restart refusal, recorded rehearsal schema vs integration scope in ADR-026/deployment/multi-node |
| [524](spec-524-coherent-projection-snapshot.md) | Coherent projection snapshot and revision capture | implemented | PostgreSQL/SQLite same-transaction snapshot+markers, write-returned revisions, stale-projection overwrite regression |
| [525](spec-525-advance-collaboration-generation.md) | Advance authoritative collaboration generation | implemented | Server monotonic bump on persisted mutations; PostgreSQL rejects divergent same-version collaboration writes; stale-node and same-version regressions |
| [526](spec-526-candidate-collaboration-persistence.md) | Candidate collaboration persistence and rejected-mutation isolation | implemented | Sharing/invitation/auth/webhook/outbox candidates commit only after durable success; failed mutation isolation regression |
| [527](spec-527-mandatory-projection-recovery.md) | Projection invalidation and mandatory recovery | implemented | Failed/uncertain persistence clears cache and requires coherent reload or fails closed; unavailable-recovery and uncertain-commit regressions |
| [528](spec-528-cross-path-recovery-regression-matrix.md) | Cross-path failure, unrelated-write and restart regression matrix | implemented | Membership/sharing/account/comment/workspace/CRDT rejected-mutation matrix and real PostgreSQL cross-node/restart matrix |
| [529](spec-529-bounded-on-publish-identity-cleanup.md) | Bounded on-publish publication identity cleanup | implemented | Shared pending-aware LIMIT delete helper; ordinary publish deletes at most 64 expired identities; 3,500-row backlog regression |
| [530](spec-530-independent-maintenance-prune-batches.md) | Independently committed maintenance prune batches with admin budget | implemented | Per-batch transaction commit, per-workspace/all-workspace budgets, pending protection, row-lock independent-commit regression |
| [531](spec-531-deadline-bounded-post-commit-validation.md) | Deadline-bounded post-commit ownership validation | implemented | Bounded post-commit clock transaction, elapsed deadline checks, workspace/worker cleanup, delayed-validation regressions |
| [532](spec-532-clustered-workload-separation.md) | Separate warm, cold, peer-invalidated and recovery clustered workloads | implemented | BenchmarkStore failure/load counters; distinct workload sections and load counts for warm/cold/peer-invalidated/recovery |
| [533](spec-533-clustered-crdt-incremental-vs-full.md) | Separate incremental and full-state clustered CRDT workloads | implemented | Previous-state-vector incremental updates vs explicit full-state updates with payload-size assertion and separate metrics |
| [534](spec-534-clustered-benchmark-correctness-assertions.md) | Fixture, mutation, final-content and snapshot-count benchmark assertions | implemented | Exact page/block cardinality, committed title/final CRDT text assertions, warm/cold/peer/recovery projection-load count checks |
| [535](spec-535-meaningful-benchmark-samples-and-p95.md) | Meaningful clustered benchmark samples and nearest-rank p95 | implemented | >=20 samples per workload, nearest-rank percentile helper and regression, sample-count enforcement in printed metrics |
| [536](spec-536-skills-projection-failure-benchmark-lessons.md) | Sixteenth-review lessons in reusable skills | implemented | Distributed/performance/deep-review skills updated for projection provenance, failed-operation isolation, deadline checks and benchmark-equivalence rules |
| [537](spec-537-study-guide-sixteenth-review.md) | Sixteenth-review study guide chapter | implemented | Chapter 19 lessons and file-map pointers for coherent projections, recovery isolation, bounded cleanup, deadlines and equivalent benchmarks |
| [538](spec-538-sixteenth-review-ledger-and-operational-evidence.md) | Sixteenth-review ledger, current open findings and schema 6→14 operational evidence | implemented | R16 ledger/current findings, schema 6→14 Docker rehearsal evidence on 2026-12-27 at df73755, reconciled docs and docs completeness test |
| [539](spec-539-worker-renewal-operation-identity.md) | Worker renewal operation identity | implemented | JobLease renewal_revision, schema v15 column, renewal increment/return, cleanup/release exact identity, digest renewal retention and PostgreSQL regression |
| [540](spec-540-conditional-worker-cleanup.md) | Conditional worker cleanup preserving newer renewals | implemented | Full-identity cleanup predicate; delayed revision-1 timeout preserves committed revision-2 renewal regression |
| [541](spec-541-overlapping-renewal-and-release-matrix.md) | Overlapping renewal, delayed release and reassignment matrix | implemented | In-memory and PostgreSQL matrix for successive renewals, equal expiration timestamps, stale release and post-reassignment delayed cleanup |
| [542](spec-542-shared-bounded-ownership-cleanup.md) | Shared bounded ownership cleanup contract | implemented | CleanupOutcome/metrics, 50ms pool/10ms lock/25ms statement budget, bounded workspace/worker cleanup/release, row-lock contention regression |
| [543](spec-543-workspace-cleanup-uncertainty-recovery.md) | Workspace cleanup uncertainty and deferred recovery | implemented | Bounded token-specific deferred cleanup queue, public retry method, cleanup metrics pending/recovered, lock-held acquisition uncertainty regression |
| [544](spec-544-post-commit-contention-matrix.md) | Real PostgreSQL post-commit contention matrix | implemented | Delayed validation + row-lock matrix for bounded worker cleanup, deferred metrics and natural TTL takeover |
| [545](spec-545-paginated-maintenance-discovery.md) | Paginated publication-maintenance workspace discovery | implemented | Eligible-workspace keyset pagination, progress cursor/has_more, bounded page lookahead, fresh/pending exclusion and resumable-budget regression |
| [546](spec-546-independent-maintenance-budgets.md) | Independent maintenance workspace, row, batch and time budgets | implemented | PublicationMaintenanceBudget limits/deadline, budgeted all-workspace and per-workspace maintenance, deadline transaction timeouts and independent-budget regression |
| [547](spec-547-maintenance-fairness-and-restartable-progress.md) | Maintenance fairness, restartable progress and startup contention | implemented | Cursor-resumable budgeted maintenance, discovery deadline transaction, fresh/pending/backlog/startup-contention regression |
| [548](spec-548-separate-deadline-cleanup-tests.md) | Separate deadline rejection, completion and cleanup tests | implemented | Dedicated late-rejection/cleanup/contention observability regression and computed delay+cleanup elapsed bounds |
| [549](spec-549-failed-gate-diagnostics-and-committed-whitespace.md) | Retain failed-gate diagnostics and check committed whitespace | implemented | Per-pass gate logs, failure diagnostics, committed-range `git diff --check`, CI/quality wiring and docs tests |
| [550](spec-550-modularize-postgres-integration-tests.md) | Modularize the PostgreSQL integration test suite | implemented | `tests/multi_node_postgres/` directory target split into support/coordination/persistence/migrations/retention/ownership modules with all 47 tests preserved |
| [551](spec-551-measure-server-lock-during-worker-coordination.md) | Measure server lock duration during worker coordination | implemented | Opt-in `worker_lock` PostgreSQL benchmark for healthy/contended claim/renew/release server-mutex hold and waiter block; results recorded in performance roadmap |
| [552](spec-552-document-compensation-identity-and-ownership-uncertainty.md) | Document compensation identity and ownership uncertainty | implemented | Schema v15 renewal identity, bounded cleanup outcomes/metrics, deferred cleanup recovery, maintenance budgets and residual verification boundaries documented in owning docs |
| [553](spec-553-skills-cleanup-lessons.md) | Record cleanup, identity and test-gate lessons in project skills | implemented | Distributed-correctness lessons Q-S and reference checklists for renewal identity, bounded/deferred cleanup, maintenance budgets, split deadline diagnostics and committed-range gates; deep-code-review checks updated |
| [554](spec-554-seventeenth-review-study-guide-and-ledger.md) | Seventeenth-review study guide, ledger and schema v15 documentation reconciliation | implemented | R17 ledger/current findings, study-guide chapter 20, docs completeness test and schema v15/47-scenario reconciliation |
| [555](spec-555-worker-coordination-outside-server-mutex.md) | Move worker lease coordination outside the shared server mutex | implemented | Lock-free ClusterWiring worker helpers; webhook/digest/browser-push claim-renew-release outside mutex; gated-coordinator mutex availability regression; waiter block drops to 0.00 ms |
| [556](spec-556-durable-deferred-ownership-cleanup.md) | Durable deferred ownership cleanup across restarts | implemented | Schema v16 `cluster_deferred_ownership_cleanups` bounded queue, persist/load/delete helpers, retry loading durable entries after restart and durable-count diagnostics; restart regression |
| [557](spec-557-periodic-background-cluster-maintenance.md) | Periodic background cluster maintenance with resumable progress | implemented | `ClusterMaintenance` trait/report, PostgreSQL adapter slice, server attachment and web-router background task with cursor resumption; adapter and scheduler regressions |
| [558](spec-558-residual-closure-and-schema-16-rolling-rehearsal.md) | Residual closure, schema 6→16 rolling rehearsal and documentation reconciliation | implemented | Outside-mutex coordination, durable deferred cleanup, background maintenance and recorded schema 6→16 Docker rehearsal at 850af42; study guide chapter 21, ledger/current findings, schema v16/v49 tests and docs completeness test |
| [559](spec-559-clustered-projection-delta-copy-reuse-and-crdt-generation-updates.md) | Clustered projection deltas, baseline COPY reuse and in-place CRDT generation updates | implemented | Page-marker delta projection loader/server cache, baseline shared-block NULL JSON COPY reuse, in-place generation-aware CRDT replacement with regressions |
| [560](spec-560-larger-benchmark-reruns-and-residual-reconciliation.md) | Larger opt-in benchmark reruns and performance-residual reconciliation | implemented | Rerun clustered/amplification/CRDT generation benchmarks, recorded in performance roadmap; review ledger, study guide chapter 22, counts and docs completeness test reconciled |
| [561](spec-561-sqlite-page-marker-projection-deltas.md) | SQLite page-marker projection deltas | implemented | Transaction-local SQLite content markers and selective changed/removed page delta projection with regression |
| [562](spec-562-content-aware-baseline-copy-reuse.md) | Content-aware baseline COPY reuse for reparsed blocks | implemented | Block content comparison excluding children lets reparsed full snapshots reuse stored block JSON; regression verifies non-canonical row reuse |
| [563](spec-563-crdt-checkpoint-generation-reset.md) | CRDT checkpoint generations and stale-client reset protocol | implemented | Deterministic compact checkpoints with generation metadata, reset broadcasts, stale-update rejection, detailed sync/update transport and cluster propagation regressions |
| [564](spec-564-baseline-reuse-in-scoped-writes.md) | Baseline-aware scoped writes and single serialization of changed blocks | implemented | Scoped PostgreSQL and SQLite page/block/full writes reuse stored block JSON for unchanged blocks; changed/new blocks serialize once |
| [565](spec-565-cluster-adapter-marker-parity.md) | Cluster adapter marker parity and tested fallback | implemented | In-repo SharedStore harness computes markers and page deltas; explicit markerless adapter regression verifies coherent-snapshot fallback |
| [566](spec-566-stale-client-reset-rebase.md) | Stale-generation client reset rebasing and offline edit preservation | implemented | `CrdtSession::rebase_after_reset`, desktop reset recovery and UI/cluster transport use; offline block text edits rebased onto checkpoint snapshot with regression |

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
| Specs 420-636 | spec/README.md | **Implemented:** canonical architecture/documentation inventory, hardened bundle markers, eighth-review ordered durable cluster publication/recovery/failure classification, Android locale, video, editor, touch-scroll and network runtime verification, and ninth-review CRDT seed generation, cluster-safe collaboration/WebSocket authorization, pre-auth upload buffering, honest local backend resolution, settings localization review ledgers and tenth-review CRDT Unicode/catch-up, WS capability, cluster background writer, switch accessibility fixes, R10 ledger, eleventh-review ordered/federated CRDT reset recovery, capability refresh, webhook retry lease and orphan auth recovery, R11 ledger, documentation audit, sequential batch delivery, reusable Rust project skills, twelfth-review authoritative persisted collaborative generations (ADR-025, spec 461), typed webhook retry persistence outcomes (spec 462), recoverable membership/account reconciliation (spec 463), immutable account submissions plus close departure ownership (spec 464), bounded video range reads outside the server lock (spec 465), typed recovery outcomes/metrics plus generation benchmarks (spec 466), review ledger completeness/operational reassessment (spec 467), account operation controller plus server-settings pending localization/accessibility (spec 468), media range allocation/contention measurements (spec 469), independent multi-node operational verification plan (spec 470), external-image command override plus recorded operational smoke verification (spec 471), production PostgreSQL shared coordination adapters/startup wiring (spec 472), the passing independent two-container rehearsal with updated readiness evidence (spec 473), backward-compatible schema v7 plus the cross-version rolling migration rehearsal (spec 474), transaction-level PostgreSQL write fencing, consistent snapshots, worker generations, deadlines/DB time, concurrent init, subscription reset, durable publication identities, required integration gates, incremental row writes and distributed-correctness guidance (specs 475-484), schema v9 legacy/mixed publication identity recovery, coherent two-phase startup snapshots, same-lease expected-revision locking, post-lock lease/worker database time, deadline-bounded acquisition, deterministic departure clock/diagnostics and subscription reset tests, scoped page/block persistence, amplification benchmarks, bounded pending-aware identity retention (schema v10/ADR-026), dynamic rolling labels plus legacy/late publication recovery rehearsal, extended skills and the fourteenth-review ledger (specs 485-498), copy-on-write structural page-diff persistence (spec 499), schema v11 collaboration snapshot hashes, proactive identity sweep, shared PostgreSQL interleaving fixtures, CRDT encoding/hydration benchmark and modularized PostgreSQL adapters (spec 500), blocked-write rolling replacement rehearsal (spec 501), follow-up verification/measurement closure (spec 502), PostgreSQL COPY snapshot staging/server-side diff with borrowed block JSON projections and batched block upserts (spec 503), CRDT delta-only authoritative replacement plus corrected benchmark fixture (spec 504), execution-time/post-commit workspace and worker ownership lifetime, schema v12 timestamp default/repair, schema v13 legacy identity trigger, cursor-ahead reset, complete clustered request benchmarks and revision-aware projection reuse, schema v14 retention index/batched cleanup, COPY breakdown, long-lived CRDT measurements, subscription error propagation, shared ownership helpers, serialization equivalence, interrupted mixed-version rehearsal, contention matrix, fifteenth ledger/current-open-findings, skill/study-guide updates and compatibility windows (specs 505-523), coherent projection snapshot+marker capture and write-returned revisions, authoritative collaboration generation advancement, candidate-state collaboration persistence and rejected-mutation isolation, mandatory recovery/fail-closed after failed or uncertain persistence across six mutation paths, bounded on-publish identity cleanup and independently committed budgeted maintenance batches, deadline-bounded post-commit workspace/worker ownership validation with cleanup, equivalent warm/cold/peer-invalidated/recovery and incremental/full-state CRDT benchmark workloads with >=20-sample nearest-rank p95 assertions, sixteenth skills/study-guide/ledger plus schema 6→14 Docker rolling evidence (specs 524-538), seventeenth-review worker renewal operation identity with schema v15 `renewal_revision`, full job/owner/generation/revision conditional cleanup and overlapping/equal-expiry/reassignment matrices, shared bounded ownership cleanup with classified outcomes/metrics, durable schema v16 deferred workspace-cleanup recovery across restart with TTL fallback, deterministic paginated maintenance workspace discovery with independent row/workspace/batch/deadline budgets and restartable progress, periodic background resumable `ClusterMaintenance` without the server lock, split and tightened deadline tests, retained failed-gate logs plus committed-range whitespace checks, modularized PostgreSQL integration tests, measured server-lock hold and outside-mutex worker lease coordination, recorded schema 6→16 Docker rolling rehearsal at `850af42`, docs/skill/study-guide/ledger reconciliation and R17 completeness tests (specs 539-558). See [current open findings](../docs/review-response.md#current-open-findings). |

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

## Desktop platform delivery

| Spec | Scope | Status |
| --- | --- | --- |
| [567](spec-567-platform-profile-directories.md) | Platform profile directories | implemented |
| [568](spec-568-desktop-startup-destinations.md) | Desktop startup destinations | implemented |
| [569](spec-569-input-and-ai-approvals.md) | Composer input and assistant approvals | implemented |
| [570](spec-570-native-client-launcher.md) | Native client launcher | implemented |
| [571](spec-571-native-server-tray.md) | Native server tray | implemented |
| [572](spec-572-browser-root-redirect.md) | Browser entry at the server root | implemented |
| [573](spec-573-background-launcher-viewports.md) | Background launcher viewports | implemented |
| [574](spec-574-documentation-truth-and-current-limitations.md) | Documentation truth and current limitations | implemented |
| [575](spec-575-release-v0-1-0-and-ghcr.md) | Release v0.1.0 and GHCR image publishing | implemented |
| [576](spec-576-data-safety-and-dogfooding-runbook.md) | Data safety and dogfooding runbook | implemented |
| [577](spec-577-typed-database-model-and-migration.md) | Typed database model and legacy migration | implemented |
| [578](spec-578-desktop-typed-database-schema-and-table.md) | Desktop typed database schema and table editor | implemented |
| [579](spec-579-persisted-typed-database-views.md) | Persisted typed database views in the desktop | implemented |
| [580](spec-580-relation-properties-and-backlinks.md) | Relation properties, relation cells and backlinks | implemented |
| [581](spec-581-decimal-number-values.md) | Exact decimal number values | implemented |
| [582](spec-582-formula-engine.md) | Safe formula engine | implemented |
| [583](spec-583-rollup-engine.md) | Rollup engine | implemented |
| [584](spec-584-offline-conflict-resolution.md) | Offline conflict resolution across checkpoint resets | implemented |
| [585](spec-585-browser-realtime-collaboration.md) | Browser real-time collaboration | implemented |
| [586](spec-586-android-physical-validation-protocol.md) | Android physical tablet validation protocol | implemented |
| [587](spec-587-openapi-contract.md) | OpenAPI 3.1 contract and conformance | implemented |
| [588](spec-588-scoped-integration-tokens.md) | Scoped integration tokens | implemented |
| [589](spec-589-sdks-and-n8n-integration.md) | TypeScript/Python SDKs and n8n integration | implemented |
| [590](spec-590-gallery-timeline-and-chart-views.md) | Gallery, Timeline and Chart views | implemented |
| [591](spec-591-benchmark-protocol.md) | Reproducible benchmark and comparison protocol | implemented |
| [592](spec-592-extension-model-decision.md) | Extension model decision | implemented |
| [593](spec-593-deferred-architecture-decisions.md) | Explicit deferral of large P2 architecture changes | implemented |
| [594](spec-594-sqlite-default-desktop.md) | SQLite as the default desktop workspace store | implemented |
| [595](spec-595-cargo-workspace-model-crate.md) | Cargo workspace with an independent domain crate | implemented |
| [596](spec-596-e2ee-vault.md) | End-to-end encrypted workspace vault | implemented |
| [597](spec-597-technical-study-guide-interview-programme.md) | Technical study guide: learning levels, questions and labs | implemented |
| [598](spec-598-remove-legacy-desktop-json-migration.md) | Remove legacy desktop JSON profile migration | implemented |
| [599](spec-599-streamline-technical-study-guide.md) | Streamline technical study guide and neutral framing | implemented |
| [600](spec-600-consistent-backup-and-uploads.md) | Consistent online backup of SQLite and uploads | implemented |
| [601](spec-601-restic-sftp-backup.md) | External Restic/SFTP backup job | implemented |
| [602](spec-602-backup-retention-and-isolation.md) | Backup retention, credential isolation and immutability | implemented |
| [603](spec-603-restore-drills-metrics-alerts.md) | Automated Restic restore drills, metrics and alerts | implemented |
| [604](spec-604-e2ee-threat-model-and-protocol.md) | E2EE threat model and OpenMLS/HPKE protocol decision | implemented |
| [605](spec-605-e2ee-device-identity-and-recovery.md) | E2EE device identity, HPKE envelopes and recovery | implemented |
| [606](spec-606-encrypted-workspace-mode-and-local-store.md) | Optional E2EE workspace mode and local ciphertext cache | implemented |
| [607](spec-607-encrypted-attachments.md) | Encrypted attachments and chunked media | implemented |
| [608](spec-608-e2ee-sharing-revocation-rotation.md) | E2EE sharing, MLS groups, revocation and rotation | implemented |
| [609](spec-609-encrypted-crdt-sync-and-rollback.md) | Encrypted CRDT sync log and rollback/equivocation detection | implemented |
| [610](spec-610-e2ee-local-search-history-export-ai-webhooks.md) | E2EE local search, history, export, AI policy and webhooks | implemented |
| [611](spec-611-e2ee-security-verification-and-recovery-gate.md) | E2EE security verification, recovery drills and release gate | implemented |
| [612](spec-612-postgres-multi-node-backup.md) | PostgreSQL multi-node backup and restore | implemented |
| [613](spec-613-configurable-backup-retention.md) | Configurable backup retention and tagging | implemented |
| [614](spec-614-desktop-e2ee-workspace-ui.md) | Desktop E2EE workspace UI and visual sharing | implemented |
| [615](spec-615-trusted-device-key-access.md) | Trusted-device key access across restarts | implemented |
| [616](spec-616-trusted-device-verification-codes.md) | Code-confirmed trusted-device verification | implemented |
| [617](spec-617-encrypted-write-boundary.md) | Reject conventional editor writes in encrypted workspaces | implemented |
| [618](spec-618-catalog-encryption.md) | Keep encrypted collaboration records separate across local catalog transitions | implemented |
| [619](spec-619-default-server-image.md) | Build the server runtime by default and pin container targets | implemented |
| [620](spec-620-stable-retention.md) | Group temporary Restic paths by stable host and tag for retention | implemented |
| [621](spec-621-backup-cycle-lock.md) | Release the Restic job lock before sleeping between backup cycles | implemented |
| [622](spec-622-revoked-recovery.md) | Detach revoked device identity during explicit recovery | implemented |
| [623](spec-623-resume-encryption.md) | Resume interrupted desktop setup from private credentials | implemented |
| [624](spec-624-legacy-enrollment.md) | Migrate only eligible legacy first-device records on snapshot load | implemented |
| [625](spec-625-pending-code-cleanup.md) | Reconcile local verification codes when challenges are replaced or retired | implemented |
| [626](spec-626-restore-smoke.md) | Initialize disposable Restic repositories and prepare container lock volumes | implemented |
| [627](spec-627-recoverable-pg-restore.md) | Publish verified media before database restore with a resumable marker | implemented |
| [628](spec-628-device-pairing.md) | Pair a new desktop through a signed public request before code confirmation | implemented |
| [629](spec-629-verified-envelope.md) | Deliver an opaque device envelope with a signed final verification | implemented |
| [630](spec-630-encrypted-share-boundary.md) | Encrypted sharing boundary | implemented |
| [631](spec-631-device-refresh.md) | Refresh visible device state and count only trusted devices for this member | implemented |
| [632](spec-632-remote-encryption-jobs.md) | Run remote encryption operations off the frame thread and bind results to the active session | implemented |
| [633](spec-633-device-module-boundaries.md) | Separate enrollment and verification handlers from workspace routing | implemented |
| [634](spec-634-desktop-recovery-drill.md) | Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery | implemented |
| [635](spec-635-deployment-rehearsal.md) | Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources | implemented |
| [636](spec-636-release-evidence.md) | Record the E2EE release boundary and require independent deployment evidence | implemented |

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








