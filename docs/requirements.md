# Requirements — ion-of-notes

## 0. Scope and constraints

- R-00: This is a clean-room implementation. Nothing inside the original
  program, its files, or its folder is read, listed, run, or decompiled.
- R-01: The application is a desktop app. The system consists of a **client**
  (window + API client) and a **server** (workspace service + optional loopback
  HTTP listener).
- R-02: All documentation and all implementation files are written in English.
- R-03: Working product name is `ion-of-notes`.
- R-04: No copied logos, brand names, photos, or long passages of text. Neutral
  shapes, gradients, and short sample copy only.
- R-05: Every feature is specified in `spec/` before implementation and built
  test-first (TDD). See `AGENTS.md`.

## 1. Functional requirements

### 1.1 Workspace and pages

- FR-01: The workspace has a name and holds an ordered set of pages.
- FR-02: A page has an id, title, icon glyph, optional parent, favorite,
  locked, offline, table-of-contents, discussions, inline-comments and archived
  flags, a list of page comments, an ordered list of blocks, optional table
  rows, and an updated timestamp.
- FR-03: Pages form a tree through `parent`; a page may have child pages.
- FR-04: The user can create a new page under any parent (or at the root).
- FR-05: The user can rename a page and change its icon.
- FR-06: The user can delete a page; deleting a page also deletes all of its
  descendants.
- FR-07: The user can mark a page as favorite / unfavorite it.
- FR-08: The sidebar shows favorites and the private page tree, and the tree
  can be expanded and collapsed.
- FR-09: Clicking a page in the sidebar opens it in the content area.
- FR-10: A breadcrumb trail shows the path from the root to the current page.

### 1.2 Blocks and editing

- FR-11: A page contains blocks of types: paragraph, heading 1/2/3, bulleted
  list, numbered list, to-do, quote, callout, code, and divider.
- FR-12: The user can edit block text directly in place.
- FR-13: The user can add a block after any block and append a block at the end.
- FR-14: The user can delete a block.
- FR-15: The user can change a block's type using a slash-command menu.
- FR-16: A to-do block has a checkbox; checking it toggles completion.
- FR-17: A code block renders in a monospace, shaded panel; a quote has a left
  bar; a callout has a shaded rounded panel; a divider is a horizontal rule.
- FR-18: The page title is editable in place and is displayed large.

### 1.3 Table database

- FR-19: A page can hold an inline typed database with a configurable data
  source schema; legacy fixed-column rows migrate into typed rows
  (implemented in `spec-577`, `spec-578`).
- FR-20: The desktop renders the typed data source as a table and persisted
  table/board/calendar/list/gallery/timeline/chart views, with columns derived
  from the schema in title-first order (implemented in `spec-578`, `spec-579`,
  `spec-590`).
- FR-21: The user can add and delete rows, edit cells according to property
  type, and add, rename or remove properties (except the required title
  property) in the schema editor (implemented in `spec-578`).
- FR-22: Select, multi-select and status options can be added and assigned as
  canonical option references; relation properties target another data source,
  validate target rows and cardinality, display target titles and expose
  backlinks (implemented in `spec-578`, `spec-580`).

### 1.4 Search and navigation

- FR-23: The user can open a quick-search dialog from the sidebar or Ctrl+K.
- FR-24: Search matches page titles and block text, case-insensitively, and
  ranks title matches above body matches.
- FR-25: Selecting a search result opens that page.
- FR-26: The user can switch between light and dark themes.

### 1.5 Client, server, and persistence

- FR-27: All UI data access goes through a `Client` that uses the `WorkspaceApi`
  contract; the UI never mutates the server's state directly.
- FR-28: The server exposes the routes listed in `AGENTS.md` and returns
  standard status codes with JSON envelopes.
- FR-29: The `--serve` flag starts a loopback HTTP/1.1 listener that dispatches
  the same requests to the same server.
- FR-30: The workspace is persisted as JSON and restored on the next start.
- FR-31: On first start (no saved file), a small neutral demo workspace is
  created.

### 1.6 Screenshot mode

- FR-32: `--screenshot <file.png>` starts the app normally, draws about 120
  frames, saves the window's picture as a PNG, and exits.
- FR-33: A build without `--screenshot` support, or a blank PNG, is a failure.

### 1.7 Self-hosted client/server collaboration (spec-011 / ADR-003)

- FR-34: The application is open source under GNU AGPL version 3. Being open source is a license
  fact, **not** emphasized in the UI: there is no free-edition card and no
  plan/feature-tier list. The window defaults to the dark theme shown in the
  supplied reference pictures.
- FR-35: The system is a client/server architecture with a **self-hosted
  server** and **accounts**. It provides a People directory (`Member`, `Role`),
  sharing with permissions (`Share`, `Access`), a versioned document
  synchronization log (`Change`, `SyncBatch`), and real-time collaboration.
- FR-36: The API is **decided** in `docs/adr/adr-003-*`: REST/JSON resources under
  `/api/v1` (loopback unversioned equivalents today) plus a WebSocket CRDT
  channel. The UI shows an "Invite members" card and a "Workspace & sync"
  Settings section, matching the pictured accounts/sharing surfaces.
- FR-43: `GET /api/export` returns the Notion-style export tree: one markdown
  file per page, folder pages linking to their children, and a `People` folder
  with membership files and a `_all.csv`.

### 1.8 Window chrome and opened states (spec-009)

- FR-37: A custom top strip spans the whole window: sidebar toggle, quick-note
  button, back/forward navigation, one active page tab, a new-tab button, and
  minimize / maximize / close controls.
- FR-38: The sidebar starts with a "Search or ask" box showing a `Ctrl+K` hint
  and ends with a "Customize sidebar" row, the invite-members card, and a local
  account row. Favorites and the private page tree are shown between them.
- FR-39: The breadcrumb bar shows the page path on the left and Share, link,
  star and more-actions controls on the right. The page column is centered,
  with a large book icon above a very large bold title. Block handles appear
  only while a block row is hovered.
- FR-40: The user can open the Library table, the Share popover, the Inbox
  panel, and a two-column Settings window; each can be closed again.
- FR-41: Back and forward navigate a history of visited pages; long page
  titles are shortened with an ellipsis in the tab strip.
- FR-42: Titles and section headings use a strong display face when one is
  available from the operating system; otherwise egui's built-in fonts are
  used.

### 1.9 Frameless window, tabs, shortcuts and the AI assistant (spec-012)

- FR-44: The OS window decorations are disabled (`with_decorations(false)`).
  The whole custom tab strip is the frame; it starts a window drag when dragged.
  No second, native frame is drawn.
- FR-45: Mail & Calendar is **out of scope**: the Settings rail offers no
  "Mail & Calendar" entry and no mail/calendar feature is implemented.
- FR-46: The tab-strip `+` (and Ctrl+T) opens an "Open in new tab…" switcher
  with a search field, filter row, "New chat" and "New page" actions, a recent
  page list grouped by Today / Past week, a live preview pane and a footer of
  keyboard hints (`Ctrl+↵`, `Ctrl+L`, `Shift+Ctrl+K`).
- FR-47: Activating a switcher row adds a tab showing the chosen page (or a new
  page / the AI chat). Tabs are selectable, closable (Ctrl+W) and reopenable
  (Ctrl+Shift+T); Ctrl+Tab / Ctrl+Shift+Tab cycle them.
- FR-48: Keyboard shortcuts from the app menu (File / Edit / View / History /
  Window / Help, shown in the supplied reference pictures) and from
  <https://www.notion.com/help/keyboard-shortcuts> are implemented through one
  pure table (`shortcuts.rs`) and translated into `Command`s. `F1` opens an
  in-app shortcut sheet; markdown prefixes (`# `, `* `, `[] `, …) change block
  types.
- FR-49: Settings -> AI assistant shows discovered models for Ollama, LM Studio
  and llama.cpp. The assistant supports the Ollama CLI and each provider's
  OpenAI-compatible HTTP API, with a native HTTP fallback for Ollama. The
  settings test requires a discovered model. It runs in the background and
  reports known loading states and streamed answer generation.
- FR-50: The preferences window follows the supplied preferences reference
  pictures: a wider navigation rail with glyphs, and the close `×` is a fixed control in the
  top-right corner (in a rounded well), never on the heading row.
- FR-51: Undo / Redo (Ctrl+Z / Ctrl+Shift+Z), duplicate page (Ctrl+D),
  copy link/name (Ctrl+L / Alt+Ctrl+L), zoom (Ctrl++/-/0), full screen (F11),
  theme (Ctrl+Shift+L), back/forward (Ctrl+[ / Ctrl+]) and reload (Ctrl+R) are
  reachable from the keyboard.

### 1.10 Interaction polish, bugs and modularity (spec-013)

- FR-52: Keyboard shortcuts are only trusted while the window has keyboard
  focus, the pointer is over the window, and the event's modifiers agree with
  the frame's held modifiers; plain keystrokes are never stolen from a focused
  text editor (pure, tested guard in `shortcuts.rs`).
- FR-53: The sidebar page list scrolls when it overflows; the search box and
  the bottom account / invite / customize group stay fixed.
- FR-54: The top bar is compact (36 px) and has no person/settings control;
  Settings is reached from the sidebar.
- FR-55: The search window and the "+" new-tab window share one layout
  (hint field, Today / Past week groups, preview pane, footer hints), with
  working show/hide highlight-pane and show/hide filters toggles (DRY,
  `ui/switcher.rs`).
- FR-56: The sidebar can be shown/hidden from the tab strip (and Ctrl+\).
- FR-57: The "..." control opens a searchable page-actions menu with
  Copy link, Copy page contents, Duplicate, Move to Trash, Appearance & layout
  (Default / Serif / Mono, Small text, Full width), Available offline /
  Lock page toggles, Archive, Version history and a Last edited footer.
- FR-58: The block "+" inserts a block below (Alt-click: above) and opens the
  block menu; the six-dot grip reorders blocks by drag and opens a
  categorized block menu on click.
- FR-59: The page icon is customizable (Emoji / Icons / Upload picker with a
  filter and Remove) and the choice is replicated into the sidebar,
  breadcrumbs, tab strip and switcher preview.
- FR-60: Code is divided by coherent responsibility, not by line count or DDD
  scaffolding (ADR-004): `ui/switcher.rs` and `ui/page_icon.rs` are separate
  cohesive modules behind the `ui.rs` facade.
- FR-61: The Settings search field filters the navigation rail by section title
  or description, moves to the first match, and reports when nothing matches
  (`ui/settings_search.rs`, spec-015).
- FR-62: The page actions menu opens a version-history window backed by
  `GET /api/pages/{id}/versions`; snapshots are listed newest first and the
  selected snapshot can be restored through `Client::update_page` (spec-015).

### 1.11 Architecture follow-up and clean-room observation (spec-016)

- FR-63: Collaboration state (members, shares, sync log, page versions) is
  persisted through a `CollabStore` port and restored on restart; a failing
  collaboration store returns an API `500` (implemented in `spec-019`).
- FR-64: A single-page edit is sent with `PATCH /api/pages/{id}` and persisted
  with debounce; full-workspace replacement is reserved for added, removed or
  reordered pages (implemented in `spec-020`).
- FR-65: Page lookup, children and breadcrumbs use a derived workspace index
  without changing the JSON shape (implemented in `spec-022`).
- FR-66: Version history has a documented retention limit (50 per page) and a
  restore is recorded as a new version (implemented in `spec-022`).
- FR-67: `ui/app.rs` is split into cohesive `commands`, `view`, `input` and
  `apply` modules behind the `ui.rs` facade; `ui/dialogs.rs` and
  `ui/render.rs` are facades over cohesive submodules (implemented in
  `spec-017`, planned in spec-016 A5).
- FR-68: Core user-visible strings (sidebar, Share, Library, page actions,
  comments and Settings) are covered by the locale key table with an English
  fallback, checked by a completeness test; remaining long-form copy is
  migrated incrementally (implemented in `spec-028`, originally planned in
  spec-016 A6).
- FR-69: Client serialization failures return an explicit `ClientError::Encode`
  instead of sending an empty body (implemented in `spec-021`).
- FR-70: The optional loopback listener serves concurrent connections without
  blocking one client behind another (implemented in `spec-021`).
- FR-71: Settings search filters the rows inside the open section, not only the
  navigation rail (implemented in spec-016 A9; both the rail and row filters are
  implemented).

### 1.12 Sharing dialog (spec-023)

- FR-72: The Share popover loads the member directory and general access,
  supports comma-separated emails with Guest/Member roles, sends invites
  through the client, refreshes the list, shows status/errors, cycles general
  access through Full/Can edit/Can view/No access, and copies the page link
  (implemented in `spec-023`). The optional invite message is delivered safely (spec-354) and no longer UI-only.
  `MemberDraft` carries a note field.

### 1.13 Library views (spec-024)

- FR-73: The Library tabs are functional (Recents / Favorites / Shared /
  Private), the More menu offers placeholder views, and rows show the owner,
  workspace source and real last-edited time (implemented in `spec-024`).

### 1.14 Settings pages (spec-025)

- FR-74: Workspace settings (name, icon, landing page, allowed domains,
  sidebar visibility, analytics, offline downloads and People toggles) are
  editable and persisted with the workspace; General / People / Offline pages
  are functional (implemented in `spec-025`). The former Sidebar page is
  retired (2026-11-12): customize-sidebar mode owns the visibility controls and
  persists tabs, sections and shortcuts in `WorkspaceSettings.sidebar_layout`.
  That mode supports drag-and-drop reordering of sections and shortcuts, and a
  custom shortcut may target Inbox, Library or Settings as well as a page.
  Workspace deletion remains disabled in this build.

### 1.15 Page actions and comments (spec-026)

- FR-75: Page actions support Copy page contents, a rendered Table of
  contents, Page discussions with add/delete comments, Inline comments toggle,
  Archive/restore and status feedback for placeholder actions; archived pages
  are hidden from normal views and listed in the Library Archive view
  (implemented in `spec-026`). Block-anchored inline comments, notifications,
  analytics and move-to remain follow-ups.

### 1.16 Internationalization coverage (spec-028)

- FR-76: Core UI labels and status messages for the sidebar, Share, Library,
  page actions, comments and Settings use a shared key table with English,
  Portuguese (Brazil) and Esperanto translations; key completeness and locale
  fallback are tested (implemented in `spec-028`). Long-form demo copy and
  remaining strings continue to be migrated incrementally.

### 1.17 Onboarding and templates (spec-027)

- FR-77: An empty, not-yet-onboarded workspace shows “What is this space for?”
  with For work / For personal life / For school; the choice persists and
  applies a starter template. A template library offers work, personal,
  course, meeting and blank templates that create real pages (implemented in
  `spec-027`). Custom templates and template search remain follow-ups.

### 1.18 Public API alignment (specs 030–038; implemented)

These requirements come from the B4 public-documentation review
(`docs/research/public-api-analysis.md`, ADR-006). Spec-030 (versioning, errors,
capabilities) is implemented; the rest are planned.

- FR-78: `/api/v2` requires a `Ion-Of-Notes-Version` header and returns a
  structured error object with `status`, `code`, `message`, `request_id` and
  optional `additional_data` (implemented in `spec-030`).
- FR-79: Connections have capabilities for content read/update/insert, comment
  read/insert and user-info visibility; permission failures return `401`/`403`
  with stable codes (foundation implemented in `spec-030`; comment/user-info
  routes arrive in spec-035).
- FR-80: List endpoints are cursor-paginated with `start_cursor`, `page_size`
  (1–100), `results`, `has_more` and an opaque `next_cursor` (implemented in
  `spec-031`).
- FR-81: Blocks use rich text objects (`text`, `mention`, `equation`) with
  annotations, `plain_text` and `href` (implemented in `spec-032`).
- FR-82: Blocks carry `object`, `id`, `parent`, timestamps, users, `in_trash`,
  `has_children` and a typed payload; block children are read/appended through
  dedicated endpoints (implemented in `spec-032`).
- FR-83: Pages in a data source carry typed property values; property items
  paginate large relation/people/rich-text values (implemented in `spec-033`).
- FR-84: A database is a container of data sources; each data source owns its
  property schema and rows (implemented in `spec-033`).
- FR-85: Views define table/board/calendar/list layouts with filters, sorts and
  configuration (implemented in `spec-034`).
- FR-86: Comments attach to pages or blocks, carry rich text, a discussion id,
  up to three attachments and an optional display name (implemented in
  `spec-035`).
- FR-87: Users distinguish people and bots, expose optional profile fields and
  respect user-info capabilities (implemented in `spec-035`).
- FR-88: Files are `file`, `file_upload` or `external`; uploads have a
  pending/uploaded/expired/failed lifecycle and temporary URLs (implemented in
  `spec-035`).
- FR-89: Webhook subscriptions verify an endpoint, sign payloads with
  HMAC-SHA256, cover every documented event type and retry failed deliveries
  (implemented in `spec-036`).
- FR-90: The server enforces rate, request-size and workspace block limits and
  returns `429`/`529`/`503` with retry guidance (implemented in `spec-037`).
- FR-91: v1 routes stay stable; v2 changes are additive unless a version bump
  is declared; clients ignore unknown response fields and treat cursors as
  opaque (versioning and v1 stability in `spec-030`; cursor opacity in
  `spec-031`).
- FR-92: Unsupported block or view types are represented explicitly instead of
  being silently dropped (implemented in `spec-032` and `spec-034`).
- FR-93: Page and callout icons use an icon object (`emoji`, `custom_emoji`,
  `icon`, `external`, `file`) rather than a bare glyph string (planned in
  spec-035).
- FR-94: Parent objects distinguish page, block, database, data source,
  workspace and agent parents (page/block in `spec-032`; database/data source
  in `spec-033`; agent parent is out of scope).
- FR-95: `--serve` uses an Axum/Tokio/Tower HTTP adapter behind the existing
  `WorkspaceApi` seam, with graceful shutdown, request IDs and `Retry-After`
  (implemented in `spec-038`).
- FR-96: Accounts authenticate with Argon2id passwords; login returns an opaque
  session token, logout revokes it, and sessions survive a server restart
  (implemented in `spec-039`).
- FR-97: `--database <path>` stores workspace, collaboration, accounts and
  sessions in SQLite; an empty database migrates the existing JSON documents
  once, and JSON remains the desktop/default fallback (implemented in
  `spec-039`).
- FR-98: `GET /ws/workspace/{id}` authenticates the socket, streams committed
  changes, replays after `?since=`, reports presence and answers ping/pong
  (implemented in `spec-040`).
- FR-99: Webhook delivery uses a rustls HTTPS sender with timeouts and no
  automatic redirects, behind an injectable `WebhookSender` port (implemented
  in `spec-041`).
- FR-100: Rate limits can use a shared SQLite store so multiple server
  instances on one database share the workspace budget (implemented in
  `spec-041`).
- FR-101: Concurrent page title/block text edits merge through Yrs state-vector
  sync and WebSocket updates, and the merged text is projected into the durable
  page snapshot (implemented in `spec-042`).
- FR-102: The desktop editor uses a client-side Yrs session for local text
  diffs, applies remote merges, and publishes cursor/selection awareness that
  renders as remote carets (implemented in `spec-043`).
- FR-103: The desktop can connect to a running server with `--server`/`--token`
  over REST and a background WebSocket, with reconnect and `?since=` resume
  (implemented in `spec-044`).
- FR-104: Settings → Server asks for the server URL, email and password, logs
  in, switches between local and remote workspaces and reports status
  (implemented in `spec-045`).
- FR-105: Every page-scoped operation, including nested blocks, comments,
  databases, data sources, views, CRDT sync/update and WebSocket messages,
  enforces the owning page's read/write share; workspace, page lists, search
  and sync return a principal-aware projection (implemented in `spec-115`).
- FR-106: Optional PostgreSQL persistence/authentication and Redis shared rate
  limits are available behind the `postgres`/`redis` features and selected via
  `ION_OF_NOTES_POSTGRES_URL`/`ION_OF_NOTES_REDIS_URL` (implemented in
  `spec-137`).
- FR-107: Moving a view or database to another page requires write access to the
  destination; file uploads record their creator and optional page, enforce that
  access and persist the uploaded body (implemented in `spec-138`).
- FR-108: Collaboration state is never replaced after a read error, the webhook
  outbox only sends durable records and never drops pending deliveries, and a
  stale sync cursor or lagged socket asks the client to resynchronize
  (implemented in `spec-139`).
- FR-109: Awareness identity comes from the session; SSRF classification covers
  mapped IPv6 and the IANA special ranges; WebSocket messages have a
  per-connection budget (implemented in `spec-140`).
- FR-110: Text edits send only the CRDT transaction, local typing persists
  through the debounced write, structural sync runs only on structural commands
  and overlays do not rebuild the background UI (implemented in `spec-141`).
- FR-111: Writes, versions, comments and blocks are attributed to the
  authenticated member; a session-store failure is a 503, not an invalid token
  (implemented in `spec-142`).
- FR-112: Read authorization and projection share one implementation between the
  mutable server and an immutable `ReadView`; v1 snapshot reads release the
  workspace lock before projecting and serializing (implemented in `spec-143`).
- FR-113: Block lookup uses a derived block→page map with verified fallback,
  refreshed after structural changes (implemented in `spec-144`).
- FR-114: Resolved bearer sessions are cached for a short TTL, bounded and
  invalidated on logout, while the auth store stays the source of truth
  (implemented in `spec-145`).
- FR-115: Undo records a page patch for text-only frames and a full workspace
  snapshot for structural commands; undo/redo move the entry without cloning
  (implemented in `spec-146`).
- FR-116: The sidebar flattens the expanded tree and renders only rows that
  intersect the viewport, keeping the scroll range (implemented in `spec-147`).
- FR-117: The WebSocket handshake accepts a Bearer header or a single-use ticket
  from `POST /api/v2/realtime/ticket`; session tokens are not accepted in the
  URL (implemented in `spec-148`).
- FR-118: Tagged releases publish a deterministic `SHA256SUMS` after every
  platform archive (implemented in `spec-149`).
- FR-119: V2 workspace, page, page-detail and search reads use a version-keyed
  immutable snapshot and project/serialize outside the workspace lock
  (implemented in `spec-150`).
- FR-120: HTTP servers publish a new read snapshot after writes (throttled for
  CRDT frames), so reads take an `Arc` instead of cloning under the lock
  (implemented in `spec-151`).
- FR-121: Invited members can register an account with a password, users can
  change their password, and the owner can reset a member's password; every
  change revokes that member's sessions (implemented in `spec-152`).
- FR-122: The server serves a minimal administrative portal at `/` and `/admin` with login,
  registration, page list/create/open, block editing, search and password forms
  (implemented in `spec-153`).
- FR-123: In the desktop editor, `Ctrl+A` first selects the focused block's
  text and a second press selects every block on the page. Text and block
  selections open one toolbar with whole-block or selected-text formats, copy,
  comment, duplicate/delete and a block-type menu (implemented in `spec-157`).
- FR-124: The selection toolbar also edits the selected range with text color,
  bold, italic, underline, strikethrough, code, links, equations and clear
  formatting; its panels compose anchored comments (with mentions and file
  attachments), pick a reaction from the shared emoji catalog and expose the
  overflow actions. The documented inline shortcuts work and structural
  toolbar actions are undoable (implemented in `spec-158`).
- FR-125: Every glyph, emoji and page icon is optically centered by its tight
  ink bounds in the large header, sidebar, breadcrumbs, tab strip, pickers and
  other wells; the invite card sizes to its content and centers the icon
  against both text lines (implemented in `spec-159`).
- FR-126: Picker cells, glyph sizes/insets, avatars, template wells, dialog
  sizes, selection-toolbar panels, library columns and inline-database cells
  take their layout values from named `ui::constants` tokens instead of
  hardcoded literals (implemented in `spec-160`).
- FR-127: The sidebar invite card keeps a visible gap from the workspace
  switcher and its labels do not start text selection (implemented in
  `spec-161`).
- FR-128: The floating selection toolbar stays anchored to the selected text
  after the editor loses focus, so consecutive toolbar clicks keep working
  (implemented in `spec-162`).
- FR-129: Inline styles (bold, italic, underline, strikethrough, code) change
  only selected characters; block hierarchy changes whole blocks. Backspace on
  an empty block deletes it and moves the caret to the neighbouring block.
  Picker filter text is vertically centered, and the emoji grid offers woman/
  man and skin-tone variations (implemented in `spec-163`).
- FR-130: Every chrome icon comes from the `egui_material_icons` Material
  Symbols outline package; the page-icon picker uses a curated, searchable
  Material catalog and stores `icon:<name>`. Old `shape:<name>` choices are
  migrated to the new prefix on load (implemented in `spec-164`).
- FR-131: Pages show their child pages as a subpage list after the body;
  deleting a page or a subpage row moves the page and its descendants to the
  trash, and the sidebar no longer offers its own New page row (implemented in
  `spec-165`).
- FR-132: Library opens page rows in a side peek by default, with switchable
  center peek, full page and new tab modes; closing the peek restores side peek
  (implemented in `spec-166`).
- FR-133: Right-clicking a Library row offers favorites, edit icon, rename,
  new tab, side peek, copy link, move and trash actions plus the last editor
  (implemented in `spec-167`).
- FR-134: The emoji picker groups emoji into localized categories, tracks the
  active section while scrolling, remembers recent choices and uses CLDR
  descriptions in the current locale; Icons stay English (implemented in
  `spec-168`).
- FR-135: Custom emoji and image upload/paste use a generic workspace
  `ImageAsset`: inputs are validated with a hard 5 MB cap, raster images
  become WebP 90% except 1-bit PNG line art which stays lossless PNG, SVG/SVGZ
  is sanitized and kept as SVG, fetching is SSRF-safe, and asset names follow
  the standardized workspace-page-date pattern (implemented in `spec-169`;
  limits in `spec-342`; media pipeline in `spec-346`; review in
  `docs/security/upload-security.md`).
- FR-136: Empty pages offer Add icon/cover/comment; comments support reactions,
  resolve/read/edit/copy/mute/delete; page comments open a Discussion side peek;
  the sidebar distinguishes blank and filled documents (implemented in
  `spec-170`).
- FR-137: Comments are anchored to character ranges, may span blocks, and each
  touched block shows its own counter and floating thread list (implemented in
  `spec-171`).
- FR-138: Commented characters are visibly marked, block threads show their
  count, the sidebar distinguishes filled/blank documents, and hiding the
  sidebar cannot crash on negative panel space (implemented in `spec-172`).
- FR-139: Discussions support replies in the side peek, replies render under
  their root, comment rows follow Notion spacing, header actions highlight the
  whole label, the floating toolbar keeps its action, and re-showing the
  sidebar is safe (implemented in `spec-173`).
- FR-140: Sending from the floating comment toolbar always creates the comment
  with its exact target, clears the input on success, keeps failures visible,
  and preserves anchors across CRDT sync (implemented in `spec-174`).
- FR-141: Local desktop v2 requests authenticate without a bearer token through
  the in-process owner, while production stores still require a session token
  (implemented in `spec-175`).
- FR-142: Hovering a comment highlights its text marker, send is an icon,
  comment lists live in each block's counter, and multi-block comments stay one
  thread with line breaks (implemented in `spec-176`).
- FR-143: Text-selection toolbar actions work reliably, each user keeps one
  reaction per comment through the emoji grid, and comment composers follow
  Notion's borderless, aligned layout (implemented in `spec-177`).
- FR-144: The emoji filter is shared, block counters sit after the content,
  marked text opens its thread and highlights on hover, comment chrome is
  vertically aligned and padded, and composers offer attach/mention/send icons
  (implemented in `spec-178`).
- FR-145: Reactions aggregate with counts and an accent state, the full emoji
  picker is reused, comment/composer chrome is vertically centered, attach uses
  the system dialog, and page/sidebar spacing follows the reference
  (implemented in `spec-179`).
- FR-146: Picker tabs are separate components, block reactions reuse the emoji
  picker, page tails add blocks implicitly, reaction emojis are centered, ISO
  dates use local time and send stays inside the composer (implemented in
  `spec-180`).
- FR-147: Counters sit outside content, picker tabs share one container, block
  reactions share the reaction chip, mentions keep their menu open on focus,
  cancel is removed and marker clicks/hover target one range (implemented in
  `spec-181`).
- FR-148: Resolve/read/mute/reaction/edit persist through the comment state API,
  remote comment writes and uploads run off the UI thread with optimistic rows,
  author/reaction identity is the authenticated member, and attachment-only
  comments are accepted (implemented in `spec-182`).
- FR-149: One cached comment projection feeds every surface, nested block order
  is respected, comment highlight layout is a single interval sweep, sidebar
  rows and picker filters are cached, and comment chrome/CTAs/avatars use the
  shared widgets and semantic layout tokens (implemented in `spec-182`).
- FR-150: Comment anchors follow text insertions, deletions and replacements
  before, inside and at the edges of their ranges, on both client and server
  paths (implemented in `spec-183`).
- FR-151: A focused block text edit records a one-block undo patch and the local
  desktop commit drains through a background store worker with a synchronous
  fallback (implemented in `spec-183`).
- FR-152: The desktop transfers and stages video in the background, preserves
  the initiating page and session, and coordinates pending media with window
  close (spec-385). The desktop reconciles video uploads with the canonical
  record from the server (spec-387). Playback files are private to the local
  profile and eligible for bounded cleanup after their retention period
  (spec-388).
- FR-153: An inline database and its active data source resolve from the
  owning page's typed database; legacy `TableRow` data migrates idempotently
  into typed property values and survives a JSON/SQLite round-trip
  (implemented in `spec-577`).
- FR-154: Number properties, formula/rollup results, numeric filters and sorts
  use exact decimals with up to nine fractional digits; JSON numbers with a
  fractional part round-trip without truncation (implemented in `spec-581`).
- FR-155: Formula properties parse a safe expression language (literals,
  property references by name/id/`prop()`, arithmetic/comparison/logical
  operators, `if`, aggregation/math/text helpers), evaluate recursively with
  cycle detection on row changes and expose `<Unsupported>` for invalid
  expressions (implemented in `spec-582`).
- FR-156: Rollup properties follow a relation to related rows and aggregate a
  target property with count, sum, average, min, max or show-original;
  invalid configurations and cycles resolve to `Unsupported` (implemented in
  `spec-583`).
- FR-157: A checkpoint generation reset rebases offline edits with a
  non-overlapping three-way text merge, preserves local property and
  structural changes and exposes overlapping or divergent edits as explicit
  conflict records with both copies (implemented in `spec-584`).
- FR-158: Native/remote clients connect to the ticket-authenticated WebSocket change
  feed and presence channel, refreshes pages on remote changes unless local
  edits are dirty, refuses to overwrite remotely changed block text, and
  reconnects with bounded backoff (implemented in `spec-585`).
- FR-159: Physical Android release approval requires the documented tablet
  validation protocol covering IME preedit/IPA, TalkBack accessibility, touch
  targets, rotation, lifecycle flush/recovery, HTTPS reconnect, history and
  complete backup/restore evidence; until then the gate stays deferred
  (protocol in `spec-586`; physical evidence for all rows including TalkBack
  recorded in `spec-679` and `spec-680`; only the independent cryptographic
  audit remains external).
- FR-160: `GET /api/v2/openapi.json` publishes an OpenAPI 3.1 document
  generated from the v2 route policy table, including every method/path,
  capability/owner/page-scope extensions, Bearer security, the required
  version header and core DTO schemas (implemented in `spec-587`).
- FR-161: Authenticated members can create, list and revoke scoped integration
  tokens independent of interactive sessions; raw tokens are returned once,
  only hashes are stored, scopes are validated and intersected with the
  member role, expiry and revocation are enforced, and tokens cannot manage
  tokens (implemented in `spec-588`).
- FR-162: Zero-dependency TypeScript/JavaScript and Python clients plus an
  importable n8n workflow cover the v2 contract with the version/Bearer
  headers, envelope decoding, pagination and scoped integration tokens
  (implemented in `spec-589`).
- FR-163: Persisted database views additionally support Gallery cards,
  Timeline date grouping and Chart grouping by a typed x property with a
  numeric y property; Form, Map and Dashboard remain explicitly unsupported
  (implemented in `spec-590`).
- FR-164: Published benchmark reports record commit, environment, fixture,
  warm-up/sample/percentile method, allocation vs resident memory and exact
  commands; cross-application comparisons use alternating runs on identical
  fixtures and checksums before any claim is made (implemented as protocol in
  `spec-591`).
- FR-165: The extension boundary is the versioned API, scoped integration
  tokens, signed webhooks, OpenAPI and official SDKs; an in-process plugin
  runtime is deferred until dogfooding proves a concrete need and must satisfy
  capability-scoped safety, versioning and compatibility criteria
  (implemented as ADR-027 in `spec-592`).
- FR-166: Desktop SQLite default migration, a Cargo workspace split and
  end-to-end encryption remain explicitly deferred until their migration,
  rollback, compatibility and measurement/threat-model criteria are met
  (implemented as ADR-028 in `spec-593`); no E2EE capability is implied.
- FR-167: The default desktop profile stores the active workspace and
  collaboration state in SQLite (`ion-of-notes.sqlite3`) and keeps catalog
  metadata and inactive snapshots in schema v6. Fresh profiles are seeded
  directly; there is no legacy desktop JSON profile migration, and failures
  remove only a newly created database while preserving pre-existing paths
  (implemented in `spec-594`; migration removed in `spec-598`).
- FR-168: The domain model is an independent workspace crate (`ion-model`)
  with infrastructure/UI dependencies excluded by compilation and an
  architecture test, while `ion_of_notes::model` remains a stable re-export
  facade for the root crate and integration tests (implemented in
  `spec-595`).
- FR-169: Clients can encrypt workspace/page snapshots end-to-end with
  Argon2id-derived AES-256-GCM envelopes (fresh salt/nonce, AAD binding
  workspace/page ids, bounded KDF parameters) and upload/download/delete the
  opaque vault through `/api/v2/e2ee/vault`; the server validates structure
  and stores ciphertext without keys, while plaintext collaborative features
  remain explicitly separate (implemented in `spec-596`).
- FR-170: The technical study guide provides the learning-level self
  assessment, 18 answered study questions, independent lab experiments, writing
  topics, benchmark case-study analysis, dogfooding incident template, neutral
  AI-assisted study guidance and a consolidated 12-week plan, and reflects
  current desktop SQLite, domain-crate and E2EE architecture
  (implemented in `spec-597`; streamlined in `spec-599`).
- FR-171: Desktop SQLite initialization seeds fresh profiles directly without
  importing legacy JSON files; unrelated JSON files remain untouched, and a
  failed open preserves pre-existing paths while removing only a newly created
  database (implemented in `spec-598`).
- FR-172: Online workspace backups take a consistent SQLite snapshot and copy
  the immutable, fsynced uploads referenced by that snapshot under a shared
  lock, while physical upload deletion takes an exclusive lock and cannot race
  the backup; failures never publish `COMMITTED` (implemented in `spec-600`).
- FR-173: An external Restic backup job stages and verifies a complete workspace
  bundle, pushes it to a configured repository with non-secret environment
  references, rejects overlapping runs, cleans staging on success/failure and
  ships in a dedicated non-root backup image/profile; server data stays
  read-only and credentials are never printed (implemented in `spec-601`).
- FR-174: Backup retention runs only through a separate admin maintenance job
  with distinct admin repository/password variables, verifies repository
  integrity and prunes `ion-of-notes` snapshots using configurable
  keep-last/daily/weekly/monthly/yearly policy; the routine backup job never
  prunes, and documentation distinguishes immutable destinations and key
  custody (implemented in `spec-602`).
- FR-175: A restore-drill CLI selects the newest, an older offset or an
  explicit `ion-of-notes` Restic snapshot, restores it into a private temporary
  directory, runs complete bundle/database/upload restoration verification,
  cleans all temporary paths and atomically writes a JSON status plus
  Prometheus success/duration/timestamp metrics with non-zero exit on failure
  (implemented in `spec-603`).
- FR-176: Optional E2EE workspaces use a documented threat model and the
  OpenMLS (RFC 9420) + HPKE (RFC 9180) protocol decision, page-permission-aware
  groups, recovery/device approval, signed rollback protection and a persistent
  reduced-trust warning in the administrative portal; the portal has no document
  editing or E2EE key access (implemented in specs 0664–0668).
- FR-177: E2EE devices have signed Ed25519 identities and X25519 HPKE keys,
  require approval by an active same-member device after the first device, use
  signed revocation, store private material only in the OS credential store and
  support opaque recovery-key envelopes bound to workspace/member plus public
  device/recovery API routes (implemented in `spec-605`).
- FR-178: An explicit per-workspace content mode can enable E2EE only for an
  empty workspace, reject plaintext content routes while enabled, and store
  only client-encrypted page blobs with revision checks via
  `/api/v2/e2ee/pages`; HKDF-SHA256 derives per-page keys from a workspace key,
  AES-256-GCM binds workspace/page AAD and the local cache stores only private
  ciphertext files (implemented in `spec-606`).
- FR-179: E2EE attachments use HKDF-SHA256 per-attachment keys and chunked
  AES-256-GCM with encrypted metadata and index/count-bound AAD; the server
  stores/retrieves opaque packages/chunks with revision checks and returns no
  metadata/plaintext, while the local cache stores private ciphertext (implemented
  in `spec-607`).
- FR-180: E2EE pages use per-page OpenMLS groups with device-bound credentials,
  KeyPackage/Welcome add flows, commit processing, epoch-rotating removal and
  encrypted application messages; E2EE page/attachment/chunk endpoints enforce
  page share ACLs and hide unreadable resources (implemented in `spec-608`).
- FR-181: E2EE page sync logs store signed hash-chained encrypted CRDT updates
  with cursor reads and active-device/signature/sequence validation; clients
  verify contiguous chains, persist trusted heads privately and fail closed on
  rollback or equivocation (implemented in `spec-609`).
- FR-182: E2EE client helpers decrypt page records for local ranked search,
  Markdown/CSV export and private encrypted history versions; local AI is allowed
  in both modes while server AI requires explicit plaintext disclosure, and
  E2EE webhook payloads are forced to empty JSON metadata (implemented in
  `spec-610`).
- FR-183: E2EE implementation has a local security verification and recovery
  gate covering encrypted backup/restore/key recovery, plaintext leak scans,
  tamper/wrong-key/rollback checks and a documented checklist requiring
  independent cryptographic review before any production-ready claim
  (implemented in `spec-611`).
- FR-184: PostgreSQL multi-node deployments have a verified logical backup
  bundle (`pg_dump --format custom`, optional shared-content archive, SHA-256
  manifest and `COMMITTED`) and restore script with hash/inventory checks and
  fresh-target enforcement; multi-node docs cover DB/content consistency,
  pgBackRest/WAL-G PITR and Restic offsite handling (implemented in
  `spec-612`).
- FR-185: Backup Restic jobs accept configurable snapshot tag, optional hourly
  and keep-within retention, dry-run maintenance, configurable interval,
  subset/counts, staging/job locks and restore-drill tag selection, with
  validation before invoking Restic and documentation of every knob
  (implemented in `spec-613`).
- FR-186: The desktop UI can create an empty E2EE workspace through the
  workspace dialog (with device enrollment, recovery envelope and one-time key
  display), enable E2EE on an empty workspace, show lock/unlock controls with
  recovery-key unlock, and expose E2EE status plus trusted-device count and
  management link in the visual share dialog (implemented in `spec-614`).
- FR-187: A trusted desktop E2EE device keeps workspace access across explicit
  locks, restarts and shutdowns through a local device identity in
  `CredentialStore` and an opaque HPKE content-key envelope sealed to that
  device and stored with its server device record; the recovery key is the
  secondary fallback when the device is new, revoked or missing its identity
  (implemented in `spec-615`).
- FR-188: E2EE devices are trusted only after explicit code-confirmed
  verification: the first device of a member is trusted on enrollment, a later
  approved device stays pending until an active trusted initiator seals a
  random six-digit comparison code to it, both devices acknowledge the matched
  code with device signatures, and the initiator confirmation records
  `trusted_at`/`trusted_by`; untrusted, revoked, tampered or unknown challenges
  fail closed (implemented in `spec-616`).

- FR-189: The unlocked desktop E2EE workspace supports selecting and creating
  pages, editing titles and plain text blocks, and saving encrypted page
  snapshots with an expected revision. Drafts stay in the client editor.
  Remote saves run in the background, departure waits for acknowledgment and
  a conflict preserves the draft (implemented in [spec 0638](../spec/spec-0638-encrypted-desktop-editor.md)).

- FR-190: Managed E2EE pages commit explicit member grants, the MLS epoch,
  device roster, delivery messages and the ciphertext revision atomically.
  Trusted active group devices sign writes. Full access manages membership,
  edit access saves the current epoch, and view access reads ciphertext.
  Device or member revocation requires removal and epoch rotation before
  further saves (implemented in [spec 0640](../spec/spec-0640-atomic-mls-sharing.md)).

- FR-191: A trusted desktop device can enable shared pages without the legacy
  workspace key, process MLS Welcomes, and edit pages at its current grants.
  Full-access devices can manage page grants and reconcile revocations from
  the editor. Pending transitions survive a lost response and can be
  resumed after restart (implemented in [spec 0641](../spec/spec-0641-desktop-mls-sharing.md)).

- FR-192: A trusted desktop can revoke another device of the same member
  after confirmation. A full-access page device can rotate an MLS epoch
  with or without a roster change (implemented in
  [spec 0642](../spec/spec-0642-desktop-mls-revocation.md)).

- FR-193: MLS-only devices can complete code-confirmed pairing without
  distributing the legacy workspace key. Legacy recovery is owner-only.
  An authenticated remote pairing attempt uses the member ID returned by
  account authentication (implemented in
  [spec 0643](../spec/spec-0643-mls-recipient-pairing.md)).

### Desktop startup, input and native integration (specs 567–571)

- Linux profiles use the XDG configuration and data directories. Windows
  profiles use Roaming AppData for preferences and Local AppData for data.
  Explicit data-root overrides apply to both paths. Existing Linux data is
  opened from the legacy location when the new data directory is absent.
- Desktop startup can restore open tabs or use the default destination.
  Default destinations include the last visited page, the first sidebar
  page, Library and the workspace assistant. New tabs can open search first.
- Comment and assistant composers share the Enter preference. Ctrl+Enter
  submits and Shift+Enter inserts a line break. The editor keeps its native
  block operations.
- The tray opens the workspace or the floating assistant according to the
  quick search preference. Global shortcuts open search and the assistant
  with the existing workspace search filters and assistant state.
- Assistant approval mode is saved per workspace. Generating text has no
  workspace write privileges. Exporting the answer as a workspace page is
  a typed action and follows the selected approval policy.
- Native server tray builds expose loopback administration and manage
  listener restart and shutdown. Headless deployments keep the same CLI.
- The Axum listener redirects browser visits at the server root to the
  administrative portal for account and administration; document editing is native-client only.

## 2. Non-functional requirements

- NFR-01: `cargo build` succeeds on stable Rust with no manual steps.
- NFR-02: `cargo test` passes and covers model, store, server, client, and PNG
  output.
- NFR-03: The window opens at 1322x861 logical points (the size of the
  reference pictures) and remains usable down to 900x600.
- NFR-04: The domain has no dependency on a particular transport. v1 runs
  offline with an in-process / loopback server; the self-hosted production
  server, accounts and network/auth concerns are adapters behind `WorkspaceApi`
  (ADR-003), never domain rules.
- NFR-05: The UI stays responsive: a single-page edit is sent with `PATCH` and
  a 5 s typing debounce with a 5 s maximum hold while typing continuously,
  and the full snapshot is reserved for structural or
  settings changes (`spec-020`). Closing before the debounce ends forces an
  immediate save and waits for acknowledgment (`spec-340`).
- NFR-06: All colors and fonts come from a single palette module
  (`ui::Palette`); all layout metrics (spacing, sizes, padding, radii) come
  from `ui::constants`. Layout constants use even numbers except the documented
  `FONT_SMALL` 13 px and `STROKE_HAIRLINE` tokens.
- NFR-07: The clean-room boundary is never crossed: no tool reads the original
  executable, its folder, its pages' code, or its assets.
- NFR-08: Implementation files contain no test code. Tests live in `tests/` as
  one integration-test crate per module; shared helpers are defined exactly once
  in `tests/common/mod.rs` (DRY).
- NFR-09: Core modules depend on trait ports, not concrete adapters
  (`WorkspaceApi`, `WorkspaceStore`, `CollabStore`), and each module has a
  single responsibility (DRY + SOLID).
- NFR-10: Every completed spec is committed to git in the same session
  (`AGENTS.md` → Commits).
- NFR-11: Search results are cached by query and workspace version; an
  unchanged frame must not call the server again (`ui/search_cache.rs`).
- NFR-12: JSON saves are atomic (temporary file + move) and a storage failure
  is reported as an API `500`, never as a silent success.
- NFR-13: `cargo fmt --check` is clean; formatting-only changes are committed
  separately from behavior changes (spec-016 A10).
- NFR-14: Server behavior is learned through public documentation, public
  behavior, exports the person already owns, and our own decided contract.
  Own-account HAR capture is **not authorized** under the strict B1 scope; if
  the scope changes, redaction and the ADR-005 checklist apply. Interception
  tools are used only on traffic we control; Wireshark is not the primary
  discovery tool and protection mechanisms are never bypassed (ADR-005,
  spec-016 Track B).
- NFR-15: An unchanged frame does not call the server, a single-page edit does
  not send a whole-workspace payload, and the loopback listener does not
  serialize independent clients (spec-016 A2/A3/A8).
- NFR-16: Documentation stays current and navigable: `docs/index.md` is the
  entry point, each concern has one owner document, and a behavior/route/
  entity/module change updates that document in the same spec (spec-029).
- NFR-17: Public API alignment is evidence-based: only public documentation,
  UI observation or our own decision is used; no private endpoint, capture or
  decompiled behavior is claimed as fact (ADR-006, `docs/research/public-api-analysis.md`).
- NFR-18: v2 limits are explicit and testable: request size, rate, block and
  schema limits return stable codes and retry guidance (implemented in
  `spec-037`).
- NFR-19: v2 is additive and backward-compatible with v1; clients ignore
  unknown fields and treat cursors as opaque (spec-030/031).
- NFR-20: Legacy data (`Block.text`, `Page.rows`) migrates to the richer v2
  model without loss (spec-032/033).
- NFR-21: The production HTTP adapter is infrastructure only; no framework type
  appears in the domain or application core (ADR-007, spec-038).
- NFR-22: Passwords are never stored in plaintext; session tokens are stored
  only as hashes and expire (ADR-008, spec-039).
- NFR-23: SQLite is an adapter behind the existing store ports; JSON and SQLite
  behave identically for the same snapshots (spec-039).
- NFR-24: Real-time changes are ordered by the sync-log sequence, resume from a
  cursor, and never block the REST path (ADR-009, spec-040).
  Cluster publication retries preserve each node's event order and all still
  pending events across publication failures within that process (spec-422).
  The node advances its event cursor only after completing the required
  effects of the current event, so transient failures leave it retryable
  (spec-423).
  When retained cluster history has a gap, reset recovery preserves the saved
  resume sequence until authoritative state is reloaded and a resync is sent
  to local realtime subscribers (spec-424).
  Event pulls are bounded and report remaining work through the observed log
  sequence. Requests that require a current cluster projection return
  temporary unavailability while that work remains (spec-426).
  Cluster document changes require a synchronous atomic snapshot adapter. A
  successful durable write establishes acceptance, and later lease holders
  repair an outdated coordinator revision from that store (spec-427).
  Cluster document and access-change publications are recorded in the same
  transaction as their originating write so a later node can deliver them
  after an outage or restart (spec-428).
  Clustered v2 document requests with a caller-provided mutation key can
  recover the accepted result after an interrupted response. A duplicate
  WebSocket CRDT update does not advance either document revision (spec-429).
  A malformed cluster CRDT event requires authoritative recovery through its
  sequence before later events can apply (spec-431).
  Multi-node self-hosted mode requires PostgreSQL and Redis adapters plus
  explicit shared media/realtime/worker declarations; startup wires shared
  revision, worker, event and content adapters behind the existing ports
  (content may use a configured shared directory or the PostgreSQL content
  table), `/ready` probes those dependencies, and synchronous stores run on
  blocking tasks in the async HTTP/WebSocket adapters (spec-472). The
  two-node container rehearsal verifies startup validation, cross-node
  auth/pages/CRDT/media, backup/restore, outage recovery and rolling node
  replacement (spec-473). Schema v7 adds trigger-maintained content size
  metadata compatible with still-running v6 nodes, and an independent
  mixed-version rolling migration rehearsal verifies one-node-at-a-time
  replacement, mixed writes/CRDT/media and the old-image schema guard
  (spec-474). Schema v8 adds durable publication identities, v9 backfills
  retained legacy publication identities and discovers post-migration
  previous-version publications at retry time, and v10 adds timestamp metadata
  for a pending-aware configurable identity retention horizon (ADR-026,
  specs 481, 485, 494). Schema v11 adds cached collaboration snapshot hashes
  and startup/maintenance identity sweeps (spec 500). Transaction-level lease
  fencing, expected-revision row locking, coherent two-phase startup snapshots,
  post-lock database-time lease and worker expiry, deadline-bounded acquisition
  including row locks and connection creation, explicit subscription resets,
  scoped page/block and copy-on-write structural page-diff persistence,
  deterministic desktop/subscription tests, modularized PostgreSQL adapters and
  measured PostgreSQL/CRDT amplification benchmarks address the
  fourteenth-review findings and follow-ups (specs 475-504); the rolling
  rehearsal also replaces a node while an old-schema write is blocked on a row
  lock (spec 501). Spec 503 stages snapshots into temp tables through COPY and
  diffs rows server-side with byte-compatible borrowed block JSON plus batched
  upserts; spec 504 records CRDT delta-only authoritative replacements and the
  corrected generation/hydration benchmark fixture (specs 503-504).
  Fifteenth-review work (specs 505-519) guarantees usable workspace/worker
  ownership after delayed ownership writes with execution-time expiry and
  post-commit validation, repairs/defaults publication identity timestamps and
  registers old-writer identities through a database trigger with a retention
  index and batched cleanup (schema v14), resets cursors ahead of authoritative
  history, reuses coherent cluster projections via lightweight revision
  markers, propagates subscription initialization failures and records
  clustered-request, COPY-staging and long-lived CRDT benchmarks. Specs 520-538
  keep review/skills/study-guide/compatibility boundaries explicit and add the
  sixteenth-review projection provenance, collaboration generation, candidate
  isolation/recovery, bounded cleanup, post-commit deadline and equivalent
  benchmark fixes; the Docker rolling rehearsal recorded schema 6→14 on
  2026-12-27 (commit `df73755`, PostgreSQL 16.16, Redis 7.4.12, artifact
  `target/review16-77547382/summary.json`). Seventeenth-review work
  (specs 539-554) adds worker renewal operation identity (schema v15
  `renewal_revision`, claim/takeover reset and renewal increment, exact
  job/owner/generation/renewal cleanup identity so stale compensation cannot
  clear a newer successful renewal), a shared bounded ownership-cleanup
  contract (50 ms pool / 10 ms lock / 25 ms statement budgets, classified
  `CleanupOutcome`, observable `OwnershipCleanupMetrics`, primary error
  preserved) for worker cleanup and workspace release, and a bounded
  token-specific deferred workspace-cleanup queue with public retry and
  pending/recovered metrics plus lease-TTL fallback. Publication maintenance
  now discovers eligible workspaces through deterministic keyset pages with
  resumable progress and independent row, workspace, batch and elapsed-time
  budgets, and startup maintenance is bounded under contention. Deadline tests
  separate late rejection, cleaned completion and contended cleanup, gate logs
  are retained under `target/gate-logs/` and committed changes are checked for
  trailing whitespace, the PostgreSQL integration suite is split into focused
  modules, and server-lock hold during worker coordination is measured
  Follow-up specs 555-558 close the earlier residuals: webhook, digest and
  browser-push worker lease claim/renew/release now run outside the shared
  server mutex through cloned `ClusterWiring` handles; deferred cleanup and
  publication maintenance run periodically in bounded resumable background
  slices; deferred cleanup entries are durable in schema v16; and the recorded
  Docker rolling migration rehearsal passed schema 6→16 on 2026-12-27 at
  commit `850af42` (PostgreSQL 16.16, Redis 7.4.12, artifact
  `target/rolling-migration/summary.json`). Specs 559-566 close the remaining
  tracked live and fallback residuals: PostgreSQL page-marker deltas (spec
  559), SQLite page-marker deltas (spec 561) and marker parity for the
  deterministic cluster harness (spec 565) load only changed/removed pages and
  changed collaboration during alternating node switches; baseline-aware COPY
  and scoped/page/block writes reuse stored block JSON for unchanged
  copy-on-write, reparsed equal and scoped-sibling blocks while genuinely
  changed/new blocks serialize once (specs 559, 562, 564); CRDT generation
  documents update in place without copying complete history, compact
  checkpoints bound retained history, stale-generation updates are rejected,
  and stale clients rebase offline block text edits onto reset snapshots with
  the new generation through generation-aware sync/update and `CrdtReset`
  broadcasts (specs 559, 563, 566); and larger opt-in
  clustered/amplification/generation benchmark matrices are rerun and recorded
  (spec 560). External custom adapters that opt out of page markers retain a
  tested coherent snapshot fallback, and physical Android checks remain the
  hardware-dependent residual.
- NFR-25: Webhook delivery uses rustls and never follows redirects
  automatically (ADR-010, spec-041).
- NFR-26: Shared rate limits are transactional and consistent across server
  instances using the same SQLite database (ADR-010, spec-041).
  Concurrent opens coordinate schema and legacy data migrations through SQLite.
  Startup reports which phase failed when database contention exceeds the wait
  budget (spec-380).
- NFR-26a: Offline SQLite workspace backups include completed upload bodies
  referenced by the database snapshot. A verified bundle restores to a fresh
  data directory with accounts, history and media (spec-381). Before
  publication, restoration verifies the database's physical integrity,
  supported schema, application records and hierarchy (spec-382).
- NFR-27: CRDT updates converge, are ordered per document and never replace the
  REST-owned block structure (ADR-011, spec-042). A REST snapshot reseed applies
  a minimal text diff so a concurrent offline append keeps its position after
  the new remote text instead of moving before it (spec-0696).
- NFR-28: Client CRDT edits do not trigger whole-page REST writes that would
  reset the server CRDT document (ADR-012, spec-043).
- NFR-29: Remote mode preserves the local `Client`/`WorkspaceApi` behavior and
  resumes the change feed from the last sequence (ADR-013, spec-044).
- NFR-30: The login form never stores or logs the password; a failed login
  leaves the local workspace active (ADR-014, spec-045).
- NFR-31: Build performance stays usable on a 16 GB machine without giving up
  incremental compilation or Cargo's default parallelism. The desktop stack
  (`eframe`, `egui`, `image`, `ui`, `screenshot`) sits behind the default-on
  `desktop` feature; core tests run with `--no-default-features`, and the
  `test` profile uses `debug = 0` while `dev` uses `line-tables-only`
  (spec-048).
- NFR-32: The server can be built and deployed without the desktop stack.
  `ion-of-notes-server` is built with `--no-default-features`, shares
  `app::serve` with the desktop `--serve` path, runs as a non-root container
  user, persists SQLite state in a named volume, exposes `/health` and shuts
  down gracefully on `SIGTERM`; Compose requires an owner password
  (spec-050).
- NFR-33: The Compose stack binds loopback by default, runs with a read-only
  root, a `/tmp` tmpfs, dropped capabilities, `no-new-privileges`, `init`, a
  stop grace period and bounded logs. `docs/operations/deployment.md` covers TLS/reverse
  proxy, backups/restore, secrets, upgrades, health/logs and multi-arch builds
  (spec-051).
- NFR-34: The server exposes `/ready` and Prometheus `/metrics`, accepts the
  owner password from a Docker secret file (`*_FILE`), and builds for
  `linux/amd64` and `linux/arm64`; the default Compose stack does not place the
  password in the environment (spec-052).
- NFR-35: The Rust toolchain is pinned by `rust-toolchain.toml`; CI actions
  are SHA-pinned and Docker/GitLab base images are digest-pinned; Renovate
  groups dependency updates and both CI systems run Cargo Audit
  (`cargo audit --deny warnings` in GitLab; `rustsec/audit-check` in GitHub)
  (spec-053).
- NFR-36: Aggregated webhook events are persisted, a background worker flushes
  and retries them with backoff, exhausted deliveries become dead letters that
  can be listed and requeued, and `/metrics` exposes the pending/dead-letter/
  delivery counts (spec-054).
- NFR-37: The desktop remembers remote session tokens through the credential
  store or a hardened local fallback. Passwords remain in memory only. The
  desktop reconnects in the background, retries incomplete legacy migration
  and reports failures to replace remembered metadata or clear locally stored
  credentials on disconnect (specs 055, 362 and 384).
- NFR-38: `compose.prod.yml` runs the app behind Caddy with automatic TLS,
  publishes only 80/443, keeps the app on the internal network, and offers an
  opt-in daily SQLite backup profile with retention (spec-056).

## 3. Requirement → spec map

| Requirement                    | Spec                                  |
| ------------------------------ | ------------------------------------- |
| R-00..R-05, NFR-01, NFR-02    | `spec-0001-project-foundation.md`      |
| FR-01..FR-10                  | `spec-0002-domain-model.md`            |
| FR-27..FR-31                  | `spec-0003-workspace-server.md`        |
| FR-27, FR-30                  | `spec-0004-client-layer.md`            |
| FR-11..FR-26, NFR-03, NFR-06  | `spec-0005-desktop-ui.md`              |
| FR-32, FR-33                  | `spec-0006-screenshot-mode.md`         |
| FR-34..FR-36, FR-43           | `spec-0011-collaborative-server.md`    |
| R-05, NFR-02, NFR-08, NFR-09  | `spec-0008-modular-architecture.md`    |
| FR-37..FR-42, NFR-03, NFR-06  | `spec-0009-visual-fidelity.md`         |
| FR-44..FR-51                  | `spec-0012-interaction-polish.md`      |
| FR-52..FR-60, NFR-10          | `spec-0013-interaction-polish-and-modularity.md` |
| FR-61, FR-62, NFR-11, NFR-12  | `spec-0015-hardening-and-performance.md` |
| FR-63..FR-71, NFR-13..NFR-15  | `spec-0016-architecture-follow-up-and-observation.md` |
| FR-68 (implemented)           | `spec-0028-i18n-coverage.md` |
| FR-71                         | `spec-0016-architecture-follow-up-and-observation.md` A9 |
| NFR-16 (documentation)        | `spec-0029-documentation-and-contributor-guide.md` |
| FR-78, FR-79, FR-91, FR-94, NFR-17, NFR-19 | `spec-0030-api-v2-foundation.md` |
| FR-80, NFR-19                 | `spec-0031-pagination.md` |
| FR-81, FR-82, FR-92, FR-93, FR-94, NFR-20 | `spec-0032-rich-text-and-blocks.md` |
| FR-83, FR-84, NFR-20          | `spec-0033-page-properties-and-data-sources.md` |
| FR-85, FR-92                  | `spec-0034-views-and-database-layouts.md` |
| FR-86..FR-88, FR-93           | `spec-0035-comments-users-and-files.md` |
| FR-89                         | `spec-0036-webhooks-and-event-delivery.md` |
| FR-90, NFR-18                 | `spec-0037-limits-and-operations.md` |
| FR-95, NFR-21                 | `spec-0038-axum-web-server-and-contract-suite.md` |
| FR-96, FR-97, NFR-22, NFR-23  | `spec-0039-sessions-and-sqlite-storage.md` |
| FR-98, NFR-24                 | `spec-0040-realtime-websocket-change-feed.md` |
| FR-99, FR-100, NFR-25, NFR-26 | `spec-0041-tls-webhooks-and-shared-limits.md` |
| FR-101, NFR-27                | `spec-0042-yrs-crdt-merge.md` |
| FR-102, NFR-28                | `spec-0043-client-yrs-and-awareness.md` |
| FR-103, NFR-29                | `spec-0044-remote-websocket-client.md` |
| FR-104, NFR-30                | `spec-0045-server-login-settings-ui.md` |
| NFR-31                        | `spec-0048-build-performance-and-desktop-feature-seam.md` |
| NFR-32                        | `spec-0050-server-container-and-compose.md` |
| NFR-33                        | `spec-0051-container-hardening-and-deployment-operations.md` |
| NFR-34                        | `spec-0052-deployment-hardening-ii.md` |
| NFR-35                        | `spec-0053-supply-chain-and-tooling.md` |
| NFR-36                        | `spec-0054-webhook-reliability.md` |
| NFR-37                        | `spec-0055-remote-mode-ux.md` |
| NFR-38                        | `spec-0056-production-compose-and-tls.md` |
| FR-67 (implemented)           | `spec-0017-ui-modularization.md` |
| FR-63 (implemented)           | `spec-0019-collaboration-persistence.md` |
| FR-64 (implemented)           | `spec-0020-per-page-writes-and-debounce.md` |
| FR-69, FR-70 (implemented)    | `spec-0021-quality-and-concurrency-baseline.md` |
| FR-65, FR-66 (implemented)    | `spec-0022-workspace-index-and-version-retention.md` |
| FR-72 (implemented)           | `spec-0023-add-members-sharing-dialog.md` |
| FR-73 (implemented)           | `spec-0024-library-views.md` |
| FR-74 (implemented)           | `spec-0025-settings-pages.md` |
| FR-75 (implemented)           | `spec-0026-page-actions-and-comments.md` |
| FR-76 (implemented)           | `spec-0028-i18n-coverage.md` |
| FR-77 (implemented)           | `spec-0027-onboarding-and-templates.md` |
| FR-105 (implemented)          | `spec-0115-resource-scoped-authorization.md` |
| FR-106 (implemented)          | `spec-0137-postgres-and-redis.md` |
| FR-107 (implemented)          | `spec-0138-resource-moves-and-uploads.md` |
| FR-108 (implemented)          | `spec-0139-collaboration-durability.md` |
| FR-109 (implemented)          | `spec-0140-awareness-ssrf-and-ws-budget.md` |
| FR-110 (implemented)          | `spec-0141-typing-and-overlay-latency.md` |
| FR-111 (implemented)          | `spec-0142-actor-identity-and-session-errors.md` |
| FR-112 (implemented)          | `spec-0143-read-view-outside-lock.md` |
| FR-113 (implemented)          | `spec-0144-block-page-index.md` |
| FR-114 (implemented)          | `spec-0145-session-cache.md` |
| FR-115 (implemented)          | `spec-0146-patch-based-undo.md` |
| FR-116 (implemented)          | `spec-0147-sidebar-virtualization.md` |
| FR-117 (implemented)          | `spec-0148-websocket-tickets.md` |
| FR-118 (implemented)          | `spec-0149-release-checksums.md` |
| FR-119 (implemented)          | `spec-0150-v2-snapshot-reads.md` |
| FR-120 (implemented)          | `spec-0151-publish-snapshot-on-write.md` |
| FR-121 (implemented)          | `spec-0152-account-lifecycle.md` |
| FR-122 (implemented)          | `spec-0153-browser-ui.md` |
| FR-123 (implemented)          | `spec-0157-block-selection-toolbar.md` |
| FR-124 (implemented)          | `spec-0158-rich-inline-toolbar.md` |
| FR-125 (implemented)          | `spec-0159-icon-centering.md` |
| FR-126 (implemented)          | `spec-0160-ui-magic-numbers.md` |
| FR-127 (implemented)          | `spec-0161-sidebar-invite-gap.md` |
| FR-128 (implemented)          | `spec-0162-stable-toolbar-anchor.md` |
| FR-129 (implemented)          | `spec-0163-inline-vs-block-formatting-and-emoji-variants.md` |
| FR-130 (implemented)          | `spec-0164-material-icon-package.md` |
| FR-131 (implemented)          | `spec-0165-subpage-lists-and-trash.md` |
| FR-132 (implemented)          | `spec-0166-library-peek-modes.md` |
| FR-133 (implemented)          | `spec-0167-library-context-menu.md` |
| FR-134 (implemented)          | `spec-0168-emoji-categories-and-localization.md` |
| FR-135 (implemented)          | `spec-0169-custom-emoji-upload.md` |
| FR-136 (implemented)          | `spec-0170-page-header-comments-and-sidebar-icons.md` |
| FR-137 (implemented)          | `spec-0171-character-anchored-comments-and-counters.md` |
| FR-138 (implemented)          | `spec-0172-comment-markers-and-sidebar-crash.md` |
| FR-139 (implemented)          | `spec-0173-replies-in-side-peek-and-comment-spacing.md` |
| FR-140 (implemented)          | `spec-0174-inline-comment-send-from-toolbar.md` |
| FR-141 (implemented)          | `spec-0175-local-v2-authentication.md` |
| FR-142 (implemented)          | `spec-0176-per-block-comment-lists.md` |
| FR-143 (implemented)          | `spec-0177-toolbar-and-notion-comment-polish.md` |
| FR-144 (implemented)          | `spec-0178-shared-emoji-filter-and-comment-chrome.md` |
| FR-145 (implemented)          | `spec-0179-reaction-chips-and-picker-reuse.md` |
| FR-146 (implemented)          | `spec-0180-picker-components-and-reaction-polish.md` |
| FR-147 (implemented)          | `spec-0181-inline-comment-focus-and-picker-parity.md` |
| FR-148 (implemented)          | `spec-0182-comment-persistence-and-frame-cost.md` |
| FR-149 (implemented)          | `spec-0182-comment-persistence-and-frame-cost.md` |
| FR-150 (implemented)          | `spec-0183-anchor-rebase-block-undo-and-async-persistence.md` |
| FR-151 (implemented)          | `spec-0183-anchor-rebase-block-undo-and-async-persistence.md` |

## 4. Scope notes (see `docs/research/unknowns.md` and ADR-003)

- **Decided direction (ADR-003, implemented):** accounts, a self-hosted server,
  document sync, sharing/permissions and real-time co-editing are implemented
  across the Axum/Tokio/Tower adapter, SQLite and optional PostgreSQL/Redis
  adapters, WebSocket change feed, Yrs CRDT merge, desktop remote transport and
  native clients plus the administrative portal (specs 030-056, 115-155, 189-190, 0664–0669).
- Rich media uploads and embedded third-party content beyond the validated
  image attachments/covers described above.
- Native Android client with progressive E2EE support; the browser is the
  administrative portal only (specs 0664–0669).
- Pricing, billing, upgrade, trial, or paywall surfaces remain out of scope
  (the app is open source; the retired `spec-007` "free edition" marketing is
  no longer reproduced).
- `spec-007` is **retired**: its "non-profit, free for all, no accounts"
  framing is superseded by the self-hosted accounts decision in ADR-003.
- **Public API alignment (implemented):** FR-78..FR-94 and NFR-17..NFR-20 come
  from the B4 public-documentation review and ADR-006; specs 030-038 implemented
  them under `/api/v2`.
- **Recent feature passes (specs 184-290):** personal/account/workspace/people
  settings, spellchecking, locale formats, calendar/mobile browser preferences,
  email notifications, Resend digests and page updates, workspace import (184-209; browser push retired in 0668);
  desktop navigation, covers, shared controls, sidebar presets, AI provider
  transport/test progress (210-221); ordered persistence, durability, recovery,
  session isolation and UI/architecture consolidation (222-259); temporary
  workspace recovery, acknowledged client replacement, catalog retry/ownership,
  non-blocking snapshots/imports/transitions, visual/security release gates,
  audit-driven async catalog publication, delayed/stopped-worker recovery,
  explicit session ownership, transition extraction, snapshot encoding errors,
  import reconciliation, recovery localization, history benchmarks and
  incremental SQLite versions, platform release privacy tests and documentation
  consolidation (260-290, excluding the unused roadmap number 287).

### Desktop workspace recovery

When changing the selected local workspace, the desktop must retain the
latest departing workspace in the catalog before replacing the active
document. Reopening after an interruption before publishing the new
selection must restore the departing workspace and its saved edits.

Desktop close must keep the viewport available until pending remote edits
are acknowledged or the local persistence worker confirms durability.
A failed save keeps the workspace available for recovery.

Desktop editor commits retain pending edits when the ordered worker reaches
capacity. A reload completes only after local pending edits are submitted.

Remote directory-backed surfaces use their cached member data while a
refresh is in flight. A failed refresh preserves the previous directory.

The desktop session layer owns catalog publication. The editor supplies a
snapshot or a proposed selection and displays any storage error returned by
the session. A failed catalog save leaves the published selection intact.

Directory-backed surfaces distinguish an in-flight request, a detected
failure and a successful empty directory. A failed refresh leaves the
last roster available and offers retry.

If an existing local profile cannot be opened, the desktop offers a
temporary workspace, explains that edits are in memory and offers a
recovery export to a new file. Closing with unexported changes requires
an explicit discard. Retrying storage cannot replace those edits until
they have been exported. After SQLite rejects the existing local database,
the desktop displays the diagnostic and can start a separate durable profile
once temporary changes have been exported. The separate profile has its own
upload directory and is selected on restart.

The desktop waits for the current workspace's save acknowledgment before
connecting to another server or returning to the local profile. A failed
acknowledgment keeps the current connection available for recovery.

A failed catalog write retains the last published selection and the accepted
snapshot awaiting publication. The editor offers a catalog retry without a
new document edit. Close and connection changes also retry the catalog.
Catalog publication and retry run off the editor thread in submission order;
superseded pending revisions are coalesced so an older snapshot cannot
overwrite a newer one, and departure waits for the pending publication.

Save confirmations, errors and pending durability feedback belong to the
active desktop workspace session. A newly installed workspace begins with
fresh save status.

Page history snapshots encode lazily but propagate encoding failures
explicitly. A failed encoding never becomes an empty persisted snapshot;
the in-memory revision remains restorable while serialization reports the
error. The opt-in release benchmark measures cold and warm whole-document
history persistence through the JSON and SQLite save paths separately from
append, including retained cached bytes and document/database size.

SQLite stores page history revisions in incremental `collab_versions` rows
while keeping the external version contract and 50-version retention. Legacy
collaboration JSON versions load unchanged and migrate into rows on the next
persist; pruning deletes rows in the same transaction, and snapshot encoding
errors propagate through the write.

A full snapshot submitted by the local editor waits for storage on the
ordered persistence worker. The catalog records that snapshot only after
the worker confirms its revision. Synchronous HTTP replacement reports
its storage result before returning.

Closing the viewport and changing the client share one pending save flow.
A close request takes precedence over a connection change that is still
waiting for storage. Coalescing undo entries does not delay autosave.

A stalled structural save leaves the viewport responsive. When the
departure deadline expires, the viewport stays open and offers recovery.


Desktop imports flush earlier changes and wait for the workspace request
off the UI thread. While the write is pending, the window shows progress.
The import enters the editor only after acknowledgment, and a requested
close waits for the operation to finish. Acknowledged pages are applied to
the local workspace and committed baseline atomically; if local application
fails, the desktop reloads and rebuilds the projection from the server
snapshot and reports an explicit status if that reload also fails.


Desktop catalog changes drain active edits before running the catalog
transaction off the UI thread. During the transaction, the editor keeps
the departing workspace selected and shows progress. Selecting a new
workspace requires confirmation of both the target snapshot and the
catalog update. A rejected transition retains the departing workspace.
If it also cannot restore the departing storage state, the editor opens
the departing document in temporary recovery mode.

The desktop owns its client and workspace catalog together behind explicit
session ownership states. A workspace operation takes those handles instead
of substituting temporary placeholder objects, and the unavailable states
reject client or catalog access. Returning handles restores the available
state; a stopped worker enters recovery ownership until the profile is
verified and reopened.

Departure state and coordination rules live separately from recovery
presentation and side effects under `src/ui/transition/`. State and
coordination modules do not depend on egui or the application window,
presentation returns explicit choices, and recovery applies them to the
session and workspace ownership.

A workspace operation that exceeds its delay threshold remains running
rather than being reported as failed. The editor shows elapsed time and
offers to keep waiting, export a recovery copy or close after completion
while the worker keeps exclusive ownership of the workspace storage.
Timing out only reports the delay; it never proves the transaction failed.

If a workspace operation worker stops without returning its handles, the
editor preserves the visible draft and enters a recovery view. The user can
export a recovery copy, reopen and verify the local profile, or explicitly
close. Reopening cannot replace an unsaved draft until it has been exported;
an unavailable profile reopens in temporary recovery mode.

The remembered remote-session file is owner-private on every released
platform: Unix writes mode `0600`, and Windows writes a protected DACL with
only the current user ACE and no inherited entries. The release assurance
matrix compiles and runs the matching platform test on each runner.

Desktop interaction regressions cover menu and dialog geometry during resize
and language changes, Escape closing a page popover and returning focus to its
trigger, save-failure content and retry accessibility, and deep sidebar tree
alignment and clipping at increased scale.

Recent import, workspace-operation and recovery messages use the locale
catalog, including named parameters and singular/plural selection. Every
desktop `ui_text` literal has an explicit key in English, Portuguese (Brazil)
and Esperanto, enforced by the i18n suite. Recovery, delayed-operation and
failure views use the shared palette surface and action-button component.

Durable collaboration stores must preserve the content of retained revisions. A write
with a duplicate revision key or conflicting content under a retained key fails
atomically. An identical retry preserves the revision, including its existing
row identity in SQLite. SQLite loads collaboration metadata and retained
versions from the same read transaction.

- Spec 617 (R18-01). Reject conventional editor writes in encrypted workspaces.

- Spec 618 (R18-02). Keep encrypted collaboration records separate across local catalog transitions.

- Spec 619 (R18-03). Build the server runtime by default and pin container targets.

- Spec 620 (R18-04). Group temporary Restic paths by stable host and tag for retention.

- Spec 621 (R18-05). Release the Restic job lock before sleeping between backup cycles.

- Spec 622 (R18-06). Detach revoked device identity during explicit recovery.

- Spec 623 (R18-08). Resume interrupted desktop setup from private credentials.

- Spec 624 (R18-09). Migrate only eligible legacy first-device records on snapshot load.

- Spec 625 (R18-10). Reconcile local verification codes when challenges are replaced or retired.

- Spec 626 (R18-12, R18-13). Initialize disposable Restic repositories and prepare container lock volumes.

- Spec 627 (R18-14). Publish verified media before database restore with a resumable marker.

- Spec 630 (R18-07). Disable conventional sharing in encrypted desktop workspaces until group changes are integrated.

- Spec 631 (R18-11, R18-15). Refresh visible device state and count only trusted devices for this member.

- Spec 632 (R18-16). Run remote encryption operations off the frame thread and bind results to the active session.

- Spec 633 (R18-07, R18-16). Separate enrollment and verification handlers from workspace routing.

- Spec 628 (R18-11, R18-17). Pair a new desktop through a signed public request before code confirmation.

- Spec 629 (R18-11, R18-17). Deliver an opaque device envelope with a signed final verification.

- Spec 634 (R18-17). Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery.

- Spec 635 (R18-03, R18-12, R18-13, R18-14). Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources.

- Spec 636 (R18-17). Record the E2EE release boundary and require independent deployment evidence.


- Spec 644 (R19-01). Preserve active encrypted editor drafts when remote refreshes complete; merge remote snapshots and record conflicts when both sides changed.


- Spec 645 (R19-02). Removed MLS devices can rejoin the same page group after fresh access; local lifecycle exposes absent, active and removed states.


- Spec 646 (R19-03). Isolate MLS page refresh failures per page while preserving valid pages and persisting successful device progress.


- Spec 647 (R19-04). Repeated MLS save requests with the same signed identity return the confirmed result, while genuine stale revisions remain conflicts; desktop saves reconcile lost acknowledgements.


- Spec 648 (R19-05). Encrypted editor conflicts preserve the draft and offer compare, save-as-new-page and confirmed reload of the remote version.


- Spec 649 (R19-07). Encrypted page access changes require a saved and confirmed revision and never publish an active local draft.


- Spec 650 (R19-06). Device revocation reports affected MLS pages and pages losing the only administering device before confirmation, without blocking emergency revocation.


- Spec 651 (R19 legacy model). Adopt two explicit workspace modes, E2EE native snapshot model and retirement of legacy vault/sharing/attachment/sync paths (ADR-030).


- Spec 652 (R19 recovery risk). Document the per-incident E2EE recovery and device-loss matrix and keep production approval gated on independent review and drills (historical gate; product support later decided by spec 0670 with disclaimer, independent audit remains outstanding verification).


- Spec 653 (R19 page model). Route private and MLS encrypted page snapshot writes through one revisioned page-record path while preserving legacy bypass guards.


- Spec 654 (R19 legacy retirement). Remove legacy vault, encrypted attachment and encrypted sync-log API routes and catalog fields.


- Spec 655 (R19 modularization). Extract the transport-neutral API contract into `ion-contract` behind the server re-export facade.


- Spec 656 (R19 modularization). Extract the cryptographic E2EE domain into `ion-e2ee` behind the model facade; remove crypto dependencies from `ion-model`.


- Spec 657 (R19 modularization). Extract the typed core client and request-based calls into `ion-client`; keep root domain extensions behind the same `Client` facade.


- Spec 658 (R19 modularization). Consolidate persistence ports into `store/ports.rs` and evaluate `ion-storage` extraction in ADR-031.


- Spec 659 (R19 modularization). Extract route policy, capabilities and OpenAPI contracts into `ion-server`; keep root server facades stable.


- Spec 660 (R19-08). Encrypted editor scheduled refresh uses a cursor-based catalog delta, avoiding full page/MLS listing and decryption when unchanged while preserving full recovery refresh on resets.


- Spec 661 (R19-09). Bound retained MLS history, index consumed KeyPackage references and support explicit stale-device recovery with a fresh Welcome.


- Spec 662 (R19 benchmarks). Add an opt-in E2EE catalog/device/history benchmark with recorded measurements and correctness assertions.


- Spec 663 (R19-11). Consolidate E2EE status matrix, editor/sharing docs and recovery evidence; production E2EE remained blocked at that point (later superseded by spec 0670 production decision with disclaimer).


- Spec 664 (R19 web strategy). Adopt native-first clients and a minimal administrative web portal; retire web document editing (ADR-032).


- Spec 665 (R19 web split). Separate account management and authentication links from `/app` using dedicated `/account`, `/auth/*`, `/invite`, `/download` and `/admin` portal routes.


- Spec 666 (R19 admin portal). Provide the minimal administrative web portal without document editing or private-key/decryption capabilities.


- Spec 667 (R19 web retirement). Remove the web document editor, search and content upload assets/routes; `/app` redirects to the administrative portal.


- Spec 668 (R19 web residual). Retire PWA manifest, service worker and browser push API/persistence; keep account portal and email notifications.


- Spec 669 (R19 consolidation). Document native-first client distribution, browser administrative boundaries and final R19 release/recovery evidence.


- Spec 670 (production decision). Permit production use of E2EE with an explicit README production disclaimer, no absolute security guarantee and independent audit still outstanding.


- Spec 671. Update project and technical study documentation for E2EE, crate boundaries, native-first portal and recent implementation evidence.


- Spec 672. Group maintainer scripts under `scripts/powershell` and `scripts/bash` with full cross-language parity and shared Python helpers for complex container rehearsals.


- Spec 673. Provide native or Docker packaging scripts for Linux, Android and Windows producing client and server artifacts with checksums and manifests.

- Spec 674. Client server settings accept multiple endpoints, fail over automatically on unreachable/503 nodes, persist the last-good node and show active/failover status.

- Spec 675. Provide physical Android ADB smoke validation/evidence and safe-area layout so system bars/cutouts never cover app chrome.

- Spec 676. Render emoji glyphs on Android via bundled egui monochrome emoji fonts instead of relying on host system fonts.

- Spec 677. Exercise Linux + Android multi-node redundancy and document offline node behavior, shared PostgreSQL/Redis requirement and rehearsal evidence.

- Spec 678. Consolidate current documentation and evidence for the scripts, packaging, failover and physical Android validation batch.
- Spec 679. Complete the remaining Android physical protocol checks with evidence and fix offline CRDT retry/merge resync and Windows Docker packaging output handling; record TalkBack and independent-audit release blockers honestly.

- Spec 680. Add the Android TalkBack accessibility bridge (AccessKit Android delegate, semantic tree/action dispatch, keyboard-reopen ordering) and verify TalkBack semantics and activation on the physical SM-X230 tablet.

- Spec 681. Make v2 mutations idempotent across endpoint failover and server restarts with durable `Idempotency-Key` response replay (R20-01).

- Spec 682. Reconcile MLS pending saves without confirming a different draft and reconcile persisted pending saves on catalog refresh (R20-02/03).

- Spec 683. Return a consistent encrypted catalog snapshot with its matching cursor and use it for full catalog loads (R20-04).

- Spec 684. Unify page editability across visual, keyboard and TalkBack inputs; non-editable pages reject edits and announce read-only state (R20-05).

- Spec 685. Publish packages transactionally with verified manifest/checksum/archive identity and reuse Android skip-build APKs without deleting them (R20-06/07).

- Spec 686. Keep the official server smoke aligned with the v2 version-header contract (R20-08).

- Spec 687. Expose MLS delayed-device recovery actions in the desktop encrypted editor and track recovery through page refresh (R20-09).

- Spec 688. Expose the E2EE editor projection, status, conflicts, read-only access and recovery actions to TalkBack (R20-12).

- Spec 689. Process incremental MLS page changes without forcing a full encrypted catalog reload (R20-10).

- Spec 690. Bound MLS refresh checkpoint work to one baseline per refresh while preserving failure isolation (R20-11).

- Spec 691. Document product support separately from technical verification and reconcile historical E2EE release-gate wording with spec 0670 (R20-14).

- Spec 692. Keep server mutation contracts in `ion-server`, guard async coordinator/presentation boundaries, and re-evaluate `ion-storage` after R20 stabilization (R20-13).

- Spec 693. Measure MLS refresh checkpoint scaling in the opt-in E2EE benchmark (R20-11).

- Spec 694. Exercise keyed block/comment/upload replay after restart and combined failover/offline/MLS recovery rehearsals (R20-01/03/09/10).

- Spec 695. Validate the physical Android TalkBack flow with the APK extracted from the verified distribution package (R20-06).

- Spec 697. Persist keyed v2 mutation effects and retryable mutation outcomes in one SQLite/PostgreSQL transaction, replay durable outcomes after restart, and cache full response bodies only after durable success (R21-01).

- Spec 698. Reconcile MLS pending saves against the acknowledged receipt revision and reject a newer draft that would overwrite an unknown peer-confirmed revision with a conflict (R21-02).

- Spec 699. Re-read MLS shared pages after pending-save reconciliation and reload cursor-bound catalogs when recovery invalidates the snapshot/delta cursor (R21-03).

- Spec 700. Use one idempotency identity (workspace, member, operation id) in memory and durable adapters and return 409 when an existing operation id is reused with a different payload (R21-04).

- Spec 701. Reconcile REST snapshot reseeds with a minimal multi-range character diff so offline middle edits keep their position across changes at both ends (R21-05).

- Spec 702. Bound the in-memory idempotency response cache by entries, bytes and retention, enforce and prune durable receipt retention, and expose cache/retention metrics and environment configuration (R21-08).

- Spec 703. Model encrypted catalog entry state (current/stale/recovery/conflict/removed), replace repeated incremental issues by page id, and disable stale/recovery entries while preserving drafts (R21-09).

- Spec 704. Publish verified package/archive pairs into immutable generations switched by one atomic current pointer so interruption never leaves divergent directory and archive versions (R21-06).

- Spec 705. Record the tested artifact path and require a well-formed tested hash that matches the packaged artifact during manifest verification (R21-07).

- Spec 706. Share one idempotency/mutation conformance contract across memory, SQLite and opt-in PostgreSQL adapters (roadmap 0706).

- Spec 707. Rehearse lost MLS acknowledgement, peer-confirmed revision, conflict rejection, consistent refresh, recovery save and SQLite/device restart in one combined test (roadmap 0707).

- Spec 708. Add an opt-in MLS mixed-failure refresh benchmark over 50/200/1000 groups and 0/10/50% page failures with duration, replay and peak RSS reporting (roadmap 0708).

- Spec 709. Surface encrypted entry conflict/stale/recovery state in editor and accessibility status while preserving drafts and conflict resolution actions (roadmap 0709).
- Spec 713. Locking an encrypted workspace with an unresolved draft conflict preserves both versions and asks the user to resolve the conflict.
- Spec 714. Bound text reconciliation search memory while preserving small multi-range edits and the shared edges of larger replacements.
- Spec 715. Desktop, accessibility and lifecycle actions use the encrypted editor save policy. Conflict and catalog availability stay associated with the affected entry.
- Spec 717. A primary click on a desktop title-bar control activates it directly. The empty title strip moves the window and the outer edge resizes it.
- Spec 722. The Linux package publisher verifies the previous directory and archive together before converting their public paths to generation links. Publication can be retried after an interrupted conversion.

- Spec 710. Re-evaluate storage boundaries after R21 and defer `ion-storage` extraction until transactional mutation, revision, retention and conformance contracts stabilize (roadmap 0710).

- Spec 711. Exercise a keyed mutation across a real Axum listener and SQLite restart/replay with metrics and durable single-effect verification (roadmap 0711).

- Spec 712. Stabilize cluster CRDT state-vector assertions by comparing decoded sorted entries instead of nondeterministic encoded map order (R21 verification follow-up).

- Spec 724. Make asynchronous keyed mutations wait for durable acknowledgement before publishing receipts, recover durable state on failure, and clear previous worker failures before admission (R23-01).

- Spec 725. Require confirmation for accessible encrypted conflict reloads and share compare/request/confirm/cancel actions between graphical and accessibility surfaces (R23-02).

- Spec 726. Centralize plain-text block editability so formatted/multi-span rich text stays read-only in graphical, accessibility and programmatic edits (R23-03).

- Spec 727. Preserve unchanged internal text anchors in the bounded Myers fallback for large REST-to-CRDT snapshot edits (R23-04).

- Spec 728. Return typed committed-without-response client outcomes, retain pending mutation identities across retries, persist typed responses for keyed mutations and reconcile committed comments on legacy 410 outcomes (R23-05).

- Spec 729. Make fallback package publication journaled and recoverable across abrupt termination (R23-06).

- Spec 730. Gate conflict Save draft as new page on an explicit private-copy capability requiring the workspace content key (R23-07).

- Spec 731. Fail closed after a failed asynchronous mutation until workspace and collaboration reload coherently and the worker confirms the durable baseline (R24-01).
- Spec 732. Publish realtime changes, CRDT resets, snapshots, comment notifications and webhook events only after durable acknowledgement, discarding effects from rejected async mutations (R24-02).
- Spec 733. Complete a pending client mutation intent only after its typed response decodes successfully; 2xx decode failures keep the idempotency key for retry (R24-03).
- Spec 734. Record explicit committed resource identity in mutation outcomes and recover comments by id on 410 instead of heuristic content matching; ambiguous legacy outcomes remain errors (R24-04).
- Spec 735. Complete a pending client intent after successful committed-resource reconciliation so a later identical submission is a new operation (R24-05).
- Spec 736. Derive client mutation identities from method, URL, raw text/binary payload and session context after building the complete request, so distinct uploads use distinct keys (R24-06).
- Spec 737. Make fallback package publication recovery idempotent per public artifact across backup/install interruptions and repeated recovery, preserving a verified pair (R24-07).
- Spec 738. Project encrypted conflict comparison titles, block contents and differences into the shared graphical/accessibility comparison surface (R24-08).
- Spec 739. Bound pending client mutation identities by digest-only entry/byte budgets and retention, fail closed at capacity, expose stats and remove completed/expired intents (R24-09).
- Spec 740. Record the R24 disposition ledger and repair stale specification references and packaging recovery documentation (R24 traceability).
- Spec 741. Reconcile an uncertain asynchronous commit against a matching durable outcome and revisions, publish deferred effects and unblock same-key replay without restart; reject unexplained ahead revisions (R25-01).
- Spec 742. Validate upload creation before maintenance, commit expired-upload pruning and creation atomically in one workspace write, and record the request outcome only with the created upload (R25-02).
- Spec 743. Track pending identities by resource path and supersede older uncertain intents after an intervening successful resource mutation, so later identical content is a new operation (R25-04).
- Spec 744. Give composite comment-with-attachment submissions an explicit operation id and reuse the confirmed upload on retries so lost comment responses never duplicate uploads or comments (R25-03).
- Spec 745. Serialize POSIX and fallback package publication/recovery with one inter-process lock and journal owner metadata so concurrent publishers wait and recover abandoned journals safely (R25-05).
- Spec 746. Compute encrypted conflict comparisons with id-indexed linear passes, reuse a cached shared projection while versions are unchanged and invalidate on edits, reloads, page switches and lock/reset (R25-06).
- Spec 747. Record the R25 dispositions for specs 0741-0746 and final verification/deferred scope (R25 traceability).
- Spec 748. Drain an ordered worker barrier before async recovery reads, preserve OutcomeUnknown without clearing recovery context, reject stale worker confirmations and preserve delayed confirmed commits through full persistence and restart (R26-01/02).
- Spec 749. Use explicit operation slots and key-matched pending completion, retain uploads referenced by pending comments, resume send/complete upload stages, and synchronize bounded attachment-cache indices (R26-03/04/05/06/07).
- Spec 750. Record the R26 disposition ledger for specs 0748-0749 and final verification/deferred scope (R26 traceability).
- Spec 751. Centralize ordinary write admission so full/collaboration/desktop snapshot writes fail closed during recovery, validate desktop snapshot source revisions, and remove blocking diagnostic reads from timeout recovery (R27-01/02/03).
- Spec 752. Preserve multi-field pending intents, protect referenced uploads under cache pressure, persist submission stage progress, reconcile intermediate upload intents and make completed uploads/comments idempotent (R27-04/05/06/07/08).
- Spec 753. Record the R27 disposition ledger for specs 0751-0752, align internal references and record final verification/deferred scope (R27 traceability).
- Spec 754. Validate canonical media names by prefix/date shape/extension instead of a fixed year and recover poisoned locale locks in visual matrix tests (R28-08).
- Spec 755. Propagate authoritative local workspace revisions after successful incremental page PATCH commits so subsequent structural desktop snapshots validate against the committed base (R28-01).
- Spec 756. Reject stale V1/V2 workspace replacements for the active workspace, require coherent snapshot revisions and operation-id deduplication/conflict checks, and propagate authoritative remote save revisions (R28-02/03).
- Spec 757. Distinguish replayed mutation receipts from current projections and refetch current comment state after replay instead of returning historical DTOs (R28-04).
- Spec 758. Persist stable upload create/complete operation ids and original send fingerprint/attachment digest in composite submissions so reconstructed retries do not duplicate uploads or strand pending intents after file changes (R28-05/07).
- Spec 759. Retain intent-keyed `CommentSubmission` state in the desktop and remote worker and execute local/remote comment creation through the composite submission API across retries and client replacement (R28-06).
- Spec 760. Record the R28 disposition ledger for specs 0754-0759, correct stale internal spec references and document revision-guarded replacement and replay behavior (R28 traceability).
- Spec 761. Bind workspace revisions to content with a deterministic revision digest, reject stale content replacements, and reconcile remote confirmations with local pending edits (R29-01).
- Spec 762. Commit desktop snapshot effect, collaboration state and durable mutation outcome atomically through the transactional snapshot store, with replay after restart (R29-02).
- Spec 763. Preserve original attachment cache key, digest and length so recovered uploads never associate old bytes with a changed local file (R29-03).
- Spec 764. Keep replayed mutation intents open until the current projection refresh succeeds and never return historical comment projections as success (R29-04/05).
- Spec 765. Centralize desktop revision/digest confirmation propagation for local comments/pages and remote structural saves, preserving pending edits (R29-06/07).
- Spec 766. Replace the unbounded desktop comment submission map with a bounded, session-scoped, expiry/pruning and in-flight protected registry with content-free counters (R29-08).
- Spec 767. Add incremental v2 duplicate and page-order commands and route desktop duplicate through the incremental command locally and remotely.
- Spec 768. Add explicit v2 trash/restore commands and keep ordinary editor structural paths incremental instead of full snapshots.
- Spec 769. Share one transactional snapshot/outcome conformance contract across SQLite and opt-in PostgreSQL adapters.
- Spec 770. Split persistence coordinator outcome and snapshot helpers into internal submodules while preserving contracts.
- Spec 771. Add a consecutive-failure and restart verification matrix with durable final-state assertions.
- Spec 772. Add opt-in revision/snapshot receipt/remote traffic benchmark matrix with recorded debug measurements.
- Spec 773. Add opt-in release-mode E2EE, AccessKit and MLS benchmark harness.
- Spec 774. Exercise available operational Restic and PostgreSQL/Redis container validation and record unrun checks honestly.
- Spec 775. Record the R29 disposition ledger, four durable guarantees and ion-storage re-evaluation through spec 0775 (R29 traceability).
- Spec 776. Validate complete page-order permutations before mutating any collection so rejected reorders preserve pages, blocks, comments, index, revision and digest across later writes and restart (R30-01).
- Spec 777. Reconcile authoritative confirmations with three-way page/field/block/entity merging and report same-field conflicts explicitly (R30-02).
- Spec 778. Recover rejected async desktop snapshots on the same instance before retry or full persistence, preserving baseline and atomic outcome (R30-03).
- Spec 779. Require matching page edit revisions on full-page PATCH, propagate returned tokens in desktop/remote flows, and retry confirmation reads without resending stale page PATCHes (R30-04).
- Spec 780. Flush and confirm pending source-page edits before duplicating a page so immediate duplicate after typing copies the new content (R30-05).
- Spec 781. Attach logical operation slots to reversible page lifecycle/move/reorder commands so a later confirmed intent supersedes older uncertain receipts (R30-06).
- Spec 782. Protect outcome-unknown/pending comment submissions from eviction and enforce byte budget accounting on every progress update without losing idempotency (R30-07, R30-08).
- Spec 783. Recompose missing parent ChildPage markers idempotently when restoring a trashed page subtree (R30-09).
- Spec 784. Carry shared typed permanent/retryable comment-operation errors through the remote worker and unify permanent-error cancellation cleanup (R30-10).
- Spec 785. Route confirmation reconciliation and conflict tracking through one shared controller used by local and remote desktop paths (R30-11 controller).
- Spec 786. Route editor PATCH/full-replace and workspace reset through versioned v2 endpoints while retaining legacy API routes (R30 legacy paths).
- Spec 787. Split server persistence coordination into admission, worker and recovery modules with guarded responsibilities (R30 architecture).
- Spec 788. Expand the shared transactional snapshot conformance contract to collaboration round trips, preserved outcomes and scoped page/block writes (R30 transactional conformance).
- Spec 789. Run a parametrized operation/failure-state matrix proving single durable effects across pre-commit, lost-response, truncated-body and restart states (R30 failure matrix).
- Spec 790. Correct benchmark methodology with coherent revision metadata, real SQLite receipts, real Axum remote traffic, the real conflict controller and AccessKit cardinality assertions (R30-11).
- Spec 791. Add an opt-in release incremental mutation benchmark for a 10,000-page SQLite-backed workspace with token/durability checks (R30-11).
- Spec 792. Run and record default-size release E2EE/AccessKit/MLS/10k-mutation and revision/traffic/receipt benchmarks with corrected methodology (R30-11).
- Spec 793. Verify R30 regressions against external PostgreSQL/Redis and a real Restic repository, updating cross-node edit-token flow (R30 external validation).
- Spec 794. Record the complete R30 disposition, residual external checks, ADR-031 amendment and study-guide R30 section (R30 traceability).
- Spec 795. Allow only one structural snapshot awaiting durable confirmation and reject queued dependent writes/collaboration after a structural snapshot failure until baseline recovery (R31-01).
- Spec 796. Centralize page edit-revision advancement across CRDT, structural, block/property, import and full-replacement write paths so stale PATCH copies are rejected everywhere (R31-02).
- Spec 797. Persist multi-page structural page mutations (create/delete/duplicate/move/trash/restore/reorder) through complete snapshots while preserving clustered page-diff scopes (R31-03).
- Spec 798. Merge page, block and collection order three ways in confirmation reconciliation, preserving remote-only reorders/insertions and reporting incompatible structural order conflicts (R31-04).
- Spec 799. Suspend desktop autosave while confirmation conflicts are unresolved and require explicit keep-local or keep-remote resolution before saving (R31-05).
- Spec 800. Supersede pending logical lifecycle intents for every affected subtree page when parent trash/restore/delete confirms (R31-06).
- Spec 801. Separate current retry attempt state from durable outcome uncertainty so an unqueued retry cannot downgrade/potentially evict a previously uncertain comment submission (R31-07).
- Spec 802. Reserve bounded recovery metadata capacity in comment submission entries so upload/comment progress survives budget pressure and resumes after local files move (R31-08).
- Spec 803. Classify local pre-request comment failures separately so they do not become permanent protected unknown entries or block registry capacity, while preserving earlier uncertainty (R31-09).
- Spec 804. Enforce the V2 block creation limit only when a mutation actually adds blocks, keeping non-creating edits working above the threshold (R31-10).
- Spec 805. Derive one shared entity-change plan (changed/removed pages, order, metadata) for revision bumping, persistence scoping and future publication/invalidation (R31 architecture).
- Spec 806. Exercise reorder, subtree trash/restore, marker and digest persistence through one shared structural conformance contract on SQLite and PostgreSQL (R31-03 external).
- Spec 807. Extend the failure matrix with heterogeneous intermediate operation chains and verify final durable state/digest across reopen (R31 test strategy).
- Spec 808. Add deterministic property tests for reconciliation identity/local preservation and generated API mutation persistence equality across SQLite reopen (R31 test strategy).
- Spec 809. Add incremental workspace save confirmation (metadata, page order, changed pages, sync cursor, reset fallback) and use it in remote save confirmation instead of full workspace GETs (R31 performance).
- Spec 810. Share autosave-blocking and explicit conflict-resolution policy (keep-local/keep-remote/save-as-copy) across conventional and encrypted editors (R31 collaboration).
- Spec 811. Record ADR-033 replacing legacy commercial-plan semantics with deployment-configured operational capacity and remove commercial upgrade wording from capacity errors (R31 product decision).
- Spec 812. Add a release benchmark for the complete remote save path using real idempotent client PATCH plus incremental confirmation bytes/latency and cursor reuse (R31 performance).
- Spec 813. Add an opt-in concurrent SQLite incremental V2 write contention benchmark with throughput, p50/p95/max and reopen integrity checks (R31 performance).
- Spec 814. Verify restored workspace semantic integrity (digest, page tree, markers, upload bodies and comment attachment references) before publishing restored bundles (R31 operational).
- Spec 815. Verify R31 regressions on real PostgreSQL/Redis and Linux desktop + Android tablet server nodes, including Redis shared rate keys and desktop-shutdown continuation on the tablet (R31 external validation).
- Spec 816. Build and physically validate the current Android client APK on the SM-X230 tablet; record Windows native installation as external/unrun (R31 platform validation).
- Spec 817. Republish the physically validated Android artifact with a verified manifest binding clean source commit and tested APK hash (R31 artifact traceability).
- Spec 818. Consolidate the R31 ledger, update ADR-031/study guide/current open findings, correct final-gate regressions in full-replacement persistence and desktop snapshot edit revisions, and run the complete final gate matrix (R31 traceability).
- Spec 819. Drive incremental confirmation deltas from the canonical workspace mutation plan so structural changes include every edited/removed descendant and marker page, with fail-closed reset when scope metadata is absent (R32-01).
- Spec 820. Recompute the workspace revision digest when applying incremental confirmation, fall back to a full snapshot on mismatch, and advance remote confirmation cursors only after verified installation (R32-01).
- Spec 821. Make page edit revisions server-owned and monotonic across workspace replacement, preserving unchanged tokens and advancing modified pages from the persisted baseline regardless of incoming values (R32-02).
- Spec 822. Restore required trashed ancestors when restoring a descendant page, preserving trashed sibling subtrees and recomposing parent markers so backups stay restorable (R32-03).
- Spec 823. Add one shared workspace structural integrity validator for page IDs, parent references, cycles, trash coherence and subpage markers, used by replacement, import, snapshot submission and restore verification (R32 integrity).
- Spec 824. Run shared digest and structural integrity verification on staged backup databases before publishing bundles, while retaining restore validation for tampered bundles (R32-03).
- Spec 825. Keep confirmation conflicts as persistent edit state across repeated/subsequent confirmations with base/local/remote/revision context until explicit resolution (R32-04).
- Spec 826. Resolve conflicts by page field, block, order, entity or deletion from chosen local/remote source, preserving independent edits and verifying postconditions/integrity before clearing; save-as-copy reidentifies internal references (R32-05).
- Spec 827. Add conventional conflict panel with comparison, keep-local/keep-remote/save-copy actions, remote discard confirmation and localized en/pt-BR/eo copy (R32-06).
- Spec 828. Expose conventional conflict comparison and resolution actions to AccessKit/TalkBack and keyboard shortcuts, preserving drafts on cancel (R32-06 accessibility).
- Spec 829. Persist unresolved E2EE conflict drafts as ciphertext-only private blobs, restore them after restart/suspension and delete them after explicit resolution (R32 E2EE durability).
- Spec 830. Share one recovery/edit lifecycle controller across conventional and encrypted editors with absorbing conflict/recovery states and explicit resolution transitions (R32 lifecycle).
- Spec 831. Fix synchronous PostgreSQL client drop inside Tokio runtime using deferred pool disposal and weak webhook server ownership, with reproducible regression coverage (R32-07).
- Spec 832. Preserve Linux and Android node logs per startup and fail the multi-node smoke on any detected panic, recording all log paths and binary hashes (R32-07).
- Spec 833. Configure shared Redis rate limits, prove a functional two-node shared workspace quota with window reset, and verify real remote client automatic failover to a secondary node sharing durable state (R32-07).
- Spec 834. Bind physical/operational evidence to exact package artifact hashes with preserved logs/checksums and report validated packaged components during package verification (R32-08).
- Spec 835. Add deterministic command-sequence invariants across memory, SQLite and opt-in PostgreSQL covering integrity, digest, revision monotonicity, confirmation equivalence, durability and backup/restore recoverability (R32 test strategy).
- Spec 836. Strengthen remote-confirmation benchmark with full workspace equality/digest validation, simultaneous/structure batches, phase timings/p99/fallback rate, and add an independent-connection SQLite writer contention benchmark (R32 performance methodology).
- Spec 837. Add automated physical Android lifecycle protocol revalidation and rerun the full physical/operational recovery rehearsal on current binaries with preserved evidence (R32 platform validation).
- Spec 838. Record the complete R32 disposition, residual checks, ADR-031 R32 evaluation, publication criteria, study-guide section and artifact-bound final evidence (R32 traceability).
- Spec 839. Reject page creation and movement under trashed or missing parents before mutation so accepted commands cannot produce backup-blocking hierarchies (R33-01).
- Spec 840. Restrict conventional page PATCH to editable content fields; reject parent/trash structural changes and validate the page candidate against shared integrity invariants before mutation (R33-01).
- Spec 841. Persist deleted-page edit revision tombstones so recreated page identities start above prior revisions and reject pre-delete PATCH tokens (R33-02).
- Spec 842. Normalize server-owned page revisions before preparing mutation responses/outcomes for PATCH, create, duplicate and import so returned DTOs match persisted state (R33-04).
- Spec 843. Consolidate page candidate integrity validation and revision normalization into one shared mutation admission pipeline used before response/outcome preparation and persistence (R33 mutation authority).
- Spec 844. Verify mutation response equals immediate GET, replay, SQLite reopen and backup/restore results for page create/PATCH/move/duplicate/replace (R33-04).
- Spec 845. Preserve encrypted E2EE conflict draft and pending-copy recovery record until persisted copy confirmation before removing any recovery representation (R33-03).
- Spec 846. Resume pending E2EE conflict-copy creation idempotently after restart and clear recovery records only after durable copy confirmation, without duplicating saved copies (R33-03).
- Spec 847. Persist/restore E2EE conflict drafts and pending copies for MLS shared-access recipients using a private per-device local recovery key when no workspace content key is available (R33-06).
- Spec 848. Normalize successive conflict transitions per resource so page/block deletions supersede prior field conflicts and remain explicitly resolvable (R33-05).
- Spec 849. Replace stringly conflict comparison with typed targets for all page/workspace/block/property/collection values and gate SaveAsCopy availability to supported page conflicts (R33-10).
- Spec 850. Make E2EE conflict-draft/copy recovery lookup event-driven with cached local draft key and per-page lookup state so stable render frames perform zero private storage reads (R33-09).
- Spec 851. Restore committed-range whitespace gate and sanitize public validation evidence (filtered application logs, removed identifiers/absolute paths, normalized checksums) while keeping raw diagnostics private (R33-08).
- Spec 852. Require typed evidence protocol version, successful status and complete physical/operational required checks before binding or certifying validated components (R33-07).
- Spec 853. Publish evidence runs atomically under run-id directories while preserving prior evidence history and preventing destination deletion/overwrite (R33-07).
- Spec 854. Automate physical SM-X230 validation of pending edits across immediate force-stop and background/resume, offline retry and non-overlapping remote conflict merge on an artifact-bound Android package (R33 physical validation).
- Spec 855. Run one shared deterministic 36-step sequence with response-GET, integrity, digest, revision and confirmation invariants across memory, SQLite, HTTP and opt-in PostgreSQL adapters (R33 roadmap test matrix).
- Spec 856. Add opt-in release benchmarks for encrypted E2EE editor frames, accumulated incremental confirmations and large subtree structural operations with explicit correctness assertions (R33 performance roadmap).
- Spec 857. Verify periodic maintenance deferred-cleanup recovery/publication pruning, expired worker lease takeover and prolonged full-cluster outage recovery in PostgreSQL tests and the Docker two-node rehearsal (R33 operational recovery).
- Spec 858. Consolidate R33 findings/specs in the ledger, ADR-031, study guide and docs; fix final-gate clippy, E2EE restart lookup and benchmark-fixture regressions; bind final artifact/operational evidence and run post-commit gates (R33 ledger).
