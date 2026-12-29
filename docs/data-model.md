# Data Model — ion-of-notes

The JSON adapter separates workspace data (`workspace.json`) from collaboration
state (`collab.json`, spec-019). SQLite and optional PostgreSQL use their own
storage layouts. Upload metadata can reference external file bodies. For
SQLite recovery use a [workspace bundle](security/persistence-integrity.md).
The domain has no egui dependency.

The stored page is a projection of collaborative edits. Its visible text does
not encode the Yrs operation history or client state vectors. See the
[worked example](technical-study-guide.md#8-crdt-in-depth-yrsyjs) before
changing replacement or restart semantics.

`ClusterWriteScope` (`Full`, `MetadataOnly`, `Page(page_id)`,
`Block { page_id, block_id }`, `Pages { changed, removed }`) is a transient
port hint, not persisted data; it selects the PostgreSQL row scope while the
transaction fence and revision checks remain identical. `ClusterRevisions`
exposes lightweight workspace/collaboration versions plus change markers so a
node can reuse a coherent local projection without loading pages/blocks/history
(spec 511).

## Entity: Workspace

| Field      | Type                | Description                                  |
| ---------- | ------------------- | -------------------------------------------- |
| `name`     | `String`            | Display name, default `ion-of-notes`           |
| `pages`    | `Vec<Page>`         | All pages, order is the sidebar order        |
| `version`  | `u64`               | Increments on every successful write         |
| `settings` | `WorkspaceSettings` | Persisted workspace preferences (spec-025)   |
| `assets` | `Vec<ImageAsset>` | Validated media assets: custom emoji, page icons, covers, block images and avatars (spec-169, spec-346); each carries an optional owning `page_id` for page-scoped authorization (spec-416) |

## Entity: ImageAsset

One validated media asset stored as base64 so JSON, SQLite and PostgreSQL share
one shape. Raster images are normalized to static WebP quality 90, except 1-bit
PNG line art (≤ 5 MB), which keeps lossless PNG. Sanitized vectors stay SVG.

| Field | Type | Description |
| ----- | ---- | ----------- |
| `id` | `String` | Stable asset id; referenced as `asset:<id>` |
| `name` | `String` | Standardized filename: `workspace-page-subpage-YYYYMMDD.webp` (or `.png`/`.svg`) with collision suffix |
| `mime` | `String` | Normalized MIME: `image/webp`, `image/png` (1-bit PNG) or `image/svg+xml` |
| `data` | `String` | Base64 encoded normalized bytes |
| `url` | `Option<String>` | Original https URL when fetched remotely |
| `width` / `height` | `u32` | Normalized pixel dimensions |
| `kind` | `ImageAssetKind` | `CustomEmoji`, `PageIcon`, `PageCover`, `ProfilePhoto`, `WorkspaceIcon` or `BlockImage` |

`Workspace` also holds a private `WorkspaceIndex` (id positions and parent →
children) that is derived state: it is skipped by serde, rebuilt after
deserialization and after add/remove, and ignored by equality (spec-022).

## Entity: WorkspaceSettings

| Field | Type | Description |
| ----- | ---- | ----------- |
| `id` | `String` | Stable local workspace id (default `local-workspace`) |
| `icon` | `String` | Workspace icon glyph |
| `landing_page` | `Option<String>` | Page opened on first landing |
| `allowed_domains` | `Vec<String>` | Domains allowed to join |
| `onboarding_completed` | `bool` | First-run onboarding was completed/dismissed |
| `workspace_purpose` | `Option<String>` | `work`, `personal` or `school` |
| `sidebar_*` | `bool` | Visibility toggles for sidebar sections |
| `show_other_apps` | `bool` | Show other apps in the sidebar |
| `analytics` | `bool` | Save/display page-view analytics |
| `offline_auto_download` | `bool` | Automatically download offline pages |
| `people_directory` | `bool` | Enable the People directory |
| `recent_activity` | `bool` | Show recent activity on profiles |
| `hover_cards` | `bool` | Show profile hover cards |
| `number_format` | `NumberFormat` | `automatic`, `dot_thousands` or `comma_thousands` (spec-061) |
| `time_format` | `TimeFormat` | `hour_24` or `hour_12` (spec-061) |
| `sidebar_layout` | `SidebarLayout` | Persisted sidebar sections and shortcuts (spec-062) |

`Workspace.settings` is serialized with the workspace document and defaults
are supplied for older files (spec-025).

## Entity: WorkspaceCatalog

The desktop catalog is persisted in `workspaces.json` beside `workspace.json`
(spec-058).

| Field | Type | Description |
| ----- | ---- | ----------- |
| `active_id` | `String` | `WorkspaceSettings.id` of the visible workspace |
| `workspaces` | `Vec<Workspace>` | Full snapshots of every known workspace |

`WorkspaceSummary` is the switcher row: `id`, `name`, `icon`, `active` and
`page_count`. The last workspace cannot be removed; deleting the active one
activates the first remaining entry.

## Entity: SidebarLayout

| Field | Type | Description |
| ----- | ---- | ----------- |
| `tabs` | `Vec<SidebarTab>` | Ordered tabs with a title, optional Material icon and optional source preset ID |
| `active_tab` | `String` | Selected sidebar tab |
| `sections` | `Vec<SidebarSection>` | Sections assigned to sidebar tabs |

`SidebarSection` has `id`, `title`, `source` (`favorites`, `private`,
`shared`, or `custom`), `shortcuts`, and `hidden`. `SidebarShortcut` has `id`, `page_id`,
`label` and `hidden`. The default layout contains Favorites and Private; a
custom section owns an explicit shortcut list (spec-062). Each shortcut also stores an opening mode or a Settings destination when applicable. Sections can cap their visible entries. Older layouts get movable built-in shortcuts when customization is first opened.

The desktop stores personal layouts per workspace and account in device
preferences. The first layout starts from the legacy workspace layout and
copies the presets marked as default. A member can add other published
presets through Customize sidebar. Each addition creates a personal copy.

Workspace settings store the published `SidebarPreset` catalog. Each preset
has a stable ID, a default or optional designation, and a single-tab
template with its own shortcuts and sections. Workspace owners publish
changes through the existing workspace settings write. The catalog defaults
to empty when loading older snapshots.

## Entity: Page

| Field               | Type                | Description                                      |
| ------------------- | ------------------- | ------------------------------------------------ |
| `id`                | `String`            | UUID v4, unique inside the workspace             |
| `title`             | `String`            | Editable page title                              |
| `icon`              | `String`            | Glyph/emoji or image reference                   |
| `parent`            | `Option<String>`    | Parent page id, `None` for a root page           |
| `appearance`        | `PageAppearance`    | Page-local font, small text, and full width. Absent values use default typography. |
| `favorite`          | `bool`              | Shown in the Favorites sidebar section           |
| `locked`            | `bool`              | Prevents editing when true (serde default false) |
| `available_offline` | `bool`              | Marks page for offline listing (serde default)   |
| `show_toc`          | `bool`              | Render the heading table of contents             |
| `discussions`       | `bool`              | Show the page-level discussion thread            |
| `inline_comments`   | `bool`              | Persist the inline-comment preference            |
| `archived`          | `bool`              | Hide from normal views; show in Library Archive  |
| `comments`          | `Vec<Comment>`      | Page-level discussion comments                   |
| `blocks`            | `Vec<Block>`        | Ordered editable content                         |
| `rows`              | `Vec<TableRow>`     | Inline table database (empty for normal pages)   |
| `created_by`        | `String`            | Page creator label (default `Workspace Owner`)   |
| `updated_at`        | `String`            | ISO-8601-like display timestamp                  |

## Entity: Comment

| Field        | Type     | Description              |
| ------------ | -------- | ------------------------ |
| `id`         | `String` | UUID v4                  |
| `author`     | `String` | Display author label     |
| `text`       | `String` | Comment body             |
| `created_at` | `String` | Display timestamp        |

## Entity: Block

| Field       | Type        | Description                                     |
| ----------- | ----------- | ----------------------------------------------- |
| `id`        | `String`    | UUID v4                                         |
| `kind`      | `BlockKind` | Rendering and behavior variant                  |
| `text`      | `String`    | Editable text (empty for a divider)             |
| `rich_text` | `Vec<RichText>` | Inline text, link, mention and equation spans |
| `image` | `Option<ImageBlock>` | Image asset, content-column width percentage and optional crop |
| `reactions` | `Vec<BlockReaction>` | Emoji range reactions (spec-158)          |
| `checked`   | `bool`      | Only meaningful for `Todo`                      |
| `collapsed` | `bool`      | Reserved for a future toggle variant            |

`BlockKind` variants: `Paragraph`, `Heading1`, `Heading2`, `Heading3`,
`Bulleted`, `Numbered`, `Todo`, `Quote`, `Callout`, `Code`, `Divider` and
`Image`, among other API block types.

An image block holds its normalized PNG in the owning page's block data.
The caption uses the block's text fields. Width is a percentage of the
editor column, and crop edges use thousandths of the original image.
Applying a crop changes the displayed region and preserves the PNG.

`BlockReaction` is `{ emoji, start, end, created_by? }`: a character range
inside the block's `text` plus the reacting member. The UI renders grouped
chips below the block and toggles the current user's reaction.

## Entity: TableRow

| Field      | Type     | Description                                    |
| ---------- | -------- | ---------------------------------------------- |
| `id`       | `String` | UUID v4                                        |
| `name`     | `String` | Row title                                      |
| `status`   | `String` | One of `Not started`, `In progress`, `Done`    |
| `assignee` | `String` | Short person label                             |
| `due`      | `String` | Short date label                               |

## Value objects

- `PageDraft { title, icon, parent }` — the create-page request body.
- `PageSummary { id, title, icon, parent, favorite }` — sidebar/list view.
- `SearchResult { page_id, page_title, snippet, score }` — search response.
- `ApiRequest { method, path, body }` / `ApiResponse { status, body }` — the
  client/server contract.
- `Envelope<T> { data: Option<T>, error: Option<String> }` — JSON response body.

## Relationships

```mermaid
erDiagram
    WORKSPACE ||--o{ PAGE : contains
    WORKSPACE ||--|| WORKSPACE_SETTINGS : has
    PAGE ||--o{ PAGE : parent_of
    PAGE ||--o{ BLOCK : contains
    PAGE ||--o{ TABLE_ROW : contains
    PAGE ||--o{ COMMENT : contains
    WORKSPACE ||--o{ MEMBER : directory
    MEMBER ||--o{ SHARE : receives
    PAGE ||--o{ SHARE : grants
    PAGE ||--o{ PAGE_VERSION : snapshots
    WORKSPACE ||--o{ CHANGE : sync_log
```

```
Workspace 1 --- * Page
Page       0..1 --- * Page        (self-referencing parent tree)
Page       1 --- * Block
Page       1 --- * TableRow
Page       1 --- * Comment
Workspace 1 --- * Member
Member     1 --- * Share
Page       1 --- * Share
Page       1 --- * PageVersion
Workspace 1 --- * Change
```

Deleting a page removes the whole subtree (all descendants), so no orphan
pages can remain. Ids are never reused. Archived pages remain in the document
but are hidden from normal views (spec-026).

## Invariants

- I1: `Workspace.pages` contains no duplicate ids.
- I2: Every non-null `parent` refers to an existing page id.
- I3: `version` only increases.
- I4: Search ranking is deterministic: title prefix > title contains > body
  contains, then by page order.

## Collaboration entities (spec-011 / ADR-003)

All in `src/collab.rs`; plain serde structs/enums with no egui, socket or file
types. They are the DTOs of the decided API.

| Entity | Fields | Purpose |
| ------ | ------ | ------- |
| `Member` | `id, name, email, role: Role` | An account / People-directory row |
| `Role` | `Owner \| Member \| Guest` | Membership type ("Workspace owner") |
| `MemberDraft` | `name, email, role` | `POST /api/members` invite body |
| `Share` | `page_id, subject, access: Access` | Permission grant; `page_id == "*"` is general |
| `Access` | `Full \| Edit \| View \| None` | Share popover levels; `can_write` for Full/Edit |
| `Change` | `seq, page_id, op, actor` | One versioned sync-log entry |
| `PageVersion` | `version, page_id, title, actor, updated_at, snapshot` | Stored page snapshot for version history |
| `ChangeOp` | `Create \| Update \| Delete \| Replace` | Mutation kind |
| `SyncBatch` | `cursor, changes, oldest_seq, reset_required` | `GET /api/sync?since=` response |
| `RealtimeEvent` | `kind, page_id, actor, payload` | WebSocket frame payload |
| `RealtimeKind` | `Presence \| Edit \| Awareness \| Sync` | Frame category |
| `RealtimeContract` | `transport, channel, events, conflict_resolution` | `GET /api/realtime` discovery |
| `ExportFile` | `path, content` | One file of the in-memory export tree |
| `CollabState` | `members, shares, changes, next_seq, versions` | Server-owned state + pure methods |

`CollabState` methods: `invite`, `set_access`, `shares_for`, `access_for`
(most-specific-first resolution), `can_write`, `record`, `changes_since`,
`record_version`, `versions_for`. It is persisted through the `CollabStore`
port (`JsonCollabStore` writes `collab.json`) and restored on startup. Version
history keeps at most `MAX_VERSIONS_PER_PAGE` (50) newest snapshots per page;
older snapshots are pruned and other pages are untouched (spec-022). The
version snapshots are read by
`Client::page_versions` and shown in the page-actions version-history window
(spec-015); restoring one writes it back through `Client::update_page`.

## Access resolution

`CollabState::access_for(page_id, subject)` resolves the most specific grant
first:

```mermaid
flowchart TD
    A[access_for page, subject] --> B{Specific share<br/>page + subject?}
    B -->|yes| R1[Return its Access]
    B -->|no| C{Page-general share<br/>page + everyone?}
    C -->|yes| R2[Return its Access]
    C -->|no| D{Workspace-general share<br/>* ?}
    D -->|yes| R3[Return its Access]
    D -->|no| R4[Access::None]
    R1 --> W{Full or Edit?}
    R2 --> W
    R3 --> W
    W -->|yes| CAN[can_write = true]
    W -->|no| CANT[can_write = false]
```

## Version history lifecycle

```mermaid
flowchart LR
    EDIT[Page mutation] --> REC[record_version]
    REC --> SNAP[Append PageVersion snapshot]
    SNAP --> PRUNE{More than 50<br/>for this page?}
    PRUNE -->|yes| DROP[Remove oldest for this page]
    PRUNE -->|no| KEEP[Keep]
    DROP --> LIST[versions_for newest first]
    KEEP --> LIST
    LIST --> RESTORE[Restore through PATCH]
    RESTORE --> EDIT
```

## Export tree (takes the described workspace export into account)

`export_tree(workspace, members) -> Vec<ExportFile>` reproduces the structure
the person supplied:

- one markdown file per page, named `Title <id>.md`;
- a page with children is a **folder**: its own markdown lists links to the
  child markdown files (URL-encoded `%20` paths) and the children live in a
  same-named directory;
- the workspace root is itself a folder page linking to top-level pages;
- a `People` folder holds `People.md` (links + `filters:`/`sort:` view
  definition), `People_all.csv`, and one person file per member containing
  `Membership Type: <role>` and `Person: <name>`;
- inline table pages emit a companion `_all.csv`.

The export is pure (no filesystem I/O); writing the ZIP/files is a future
infrastructure adapter.

```mermaid
flowchart TD
    ROOT[Workspace root folder page] --> P1[Page A.md]
    ROOT --> P2[Page B.md]
    P1 --> C1[Child.md]
    P1 --> DIR[Page A directory]
    DIR --> C1
    ROOT --> PEOPLE[People folder]
    PEOPLE --> PM[People.md]
    PEOPLE --> PC[People_all.csv]
    PEOPLE --> M1[Owner.md]
    P2 --> CSV[Page B_all.csv]
```

## Target data model (v2, implemented)

The B4 public API review (`docs/research/public-api-analysis.md`, ADR-006) adds a richer
target model. It is scheduled across specs 030–039; the v1 entities above
remain the compatibility projection. The rich text/block side (spec-032),
properties/data sources (spec-033), views (spec-034), comments/users/files
(spec-035), webhooks (spec-036), limits (spec-037), the Axum adapter (spec-038)
and accounts/sessions (spec-039) are implemented.

Comments support an optional inline anchor `{ block_id, start, end }` with
character offsets inside that block; the server validates ownership and range
(spec-131).

```mermaid
erDiagram
    WORKSPACE ||--o{ PAGE : contains
    WORKSPACE ||--o{ DATABASE : contains
    DATABASE ||--o{ DATA_SOURCE : contains
    DATA_SOURCE ||--o{ PAGE : rows
    DATA_SOURCE ||--o{ PROPERTY : schema
    PAGE ||--o{ BLOCK : content
    PAGE ||--o{ PROPERTY_VALUE : values
    PAGE ||--o{ COMMENT : comments
    BLOCK ||--o{ COMMENT : comments
    PAGE ||--o{ VIEW : views
    DATABASE ||--o{ VIEW : views
    PAGE ||--o{ FILE : files
    WORKSPACE ||--o{ WEBHOOK_SUBSCRIPTION : webhooks
    WEBHOOK_SUBSCRIPTION ||--o{ WEBHOOK_EVENT : delivers
    WEBHOOK_EVENT ||--o{ WEBHOOK_DELIVERY : attempts
    WORKSPACE ||--o{ ACCOUNT : accounts
    ACCOUNT ||--o{ SESSION : sessions
```

| Entity | Key fields | Spec |
| ------ | ---------- | ---- |
| `RichText` | `type`, text/mention/equation, `annotations`, `plain_text`, `href` | 032 |
| `Block` | `object`, `id`, `parent`, timestamps, users, `in_trash`, `has_children`, typed payload | 032 |
| `Property` | `id`, `name`, `type`, type-specific config | 033 |
| `PropertyValue` | typed value (title, rich_text, exact decimal number, select, status, date, relation, formula, rollup, …) | 033, 581, 582, 583 |
| `DataSource` | `id`, `title`, `properties`, `parent`, `database_parent` | 033 |
| `Database` | `id`, `title`, `data_sources`, `parent`, `is_inline` | 033 |
| `View` | `id`, `data_source_id`, `name`, `type`, `filter`, `sorts`, `configuration` | 034 |
| `Comment` | `id`, `parent`, `discussion_id`, `rich_text`, `attachments`, `display_name`, `resolved`, `read`, `muted`, `reactions` | 035, 182 |
| `CommentInput` | `parent`, `discussion_id`, `property_id`, `anchor`, `rich_text`, `attachments`, `display_name` | 035 |
| `CommentStateInput` | optional `resolved`, `read`, `muted`, `reaction.emoji`, `rich_text`; the actor for a reaction comes from the connection | 182 |
| `TextEdit` | `at`, `delete` (characters), `insert`; maps old anchor offsets onto new text | 183 |
| `User` | `id`, `type` (person/bot), `name`, `avatar_url`, profile/bot fields | 035 |
| `FileObject` | `type` (file/file_upload/external), URL or upload id | 035 |
| `FileUpload` | `id`, `status`, `filename`, `content_type`, `content_length`, URLs, `created_by`, `page_id`; the body lives in the uploads directory | 035, 138 |
| `WebhookSubscription` | `id`, `url`, `events`, `verification_token`, `status`, `created_at` | 036 |
| `WebhookEvent` | `id`, `timestamp`, `workspace_id`, `subscription_id`, `integration_id`, `type`, `authors`, `accessible_by`, `entity`, `data`, `attempt_number` | 036 |
| `WebhookDelivery` | `id`, `subscription_id`, `event_id`, `payload`, `attempts`, `last_status`, `last_error`, `delivered`, `next_attempt_at` | 036 |
| `Account` | `id`, `member_id`, `email`, `password_hash` (Argon2id PHC), `created_at` | 039 |
| `Session` | `token_hash` (SHA-256), `member_id`, `created_at`, `expires_at` | 039 |
| `ApiToken` | `id`, `member_id`, `name`, `token_hash` (SHA-256), `scopes`, `created_at`, `expires_at` | 588 |
| `EncryptedVault` | opaque `EncryptedEnvelope` (version, Argon2id `KdfParams`, nonce, ciphertext) + `updated_at`/`updated_by` | 596 |
| `EncryptedEnvelope` | client-side AES-256-GCM authenticated ciphertext; server never receives the passphrase | 596 |
| `EmailToken` | `token_hash` (SHA-256), `email`, `purpose` (`verify_email`/`reset_password`), `created_at`, `expires_at`, `consumed_at` | 347, 348 |
| `email_verified` | verified email row keyed by address | 348 |
| `RateLimitEntry` | `key`, `window_start`, `count` (SQLite `rate_limits`) | 041 |
| `CrdtDocument` | one Yrs `Doc` per page: `title` + `block:<id>` text | 042 |
| `Awareness` | `session_id`, `member_id`, `name`, `color`, `page_id`, `block_id`, `index`, `selection_end` | 043 |
| `ServerMessage` | `ready`, `change`, `presence`, `pong`, `error` (tagged by `type`) | 040 |
| `ClientMessage` | `ping` | 040 |
| `PresenceMember` | `session_id`, `member_id`, `name`, `state` | 040 |
| `ListResponse<T>` | `object:"list"`, `type`, `results`, `has_more`, `next_cursor` | 031 |
| `ApiError` | `object:"error"`, `status`, `code`, `message`, `request_id`, `additional_data` | 030 |

### Migration rules

- `Block.text` remains readable and is exposed as one `RichText` object; saving
  writes `rich_text` and does not lose text.
- `Page.rows` becomes a default data source with `name`, `status`, `assignee`
  and `due` properties; the old shape is a read-only projection until the UI
  migrates.
- `Page.parent` becomes a `Parent` object; a page-only parent is the
  compatibility case.
- `Comment` keeps `author`/`text` as a compatibility projection of
  `created_by`/`rich_text`.
- `Member` keeps `name`/`email`/`role`; the v2 `User` adds `type`, avatar and
  bot fields.
- The default desktop profile uses SQLite (`ion-of-notes.sqlite3`) for the
  active workspace, collaboration, sessions, API tokens and the desktop catalog
  metadata/inactive workspace snapshots (`desktop_catalog`,
  `desktop_workspace_snapshots`, schema v6). Fresh profiles are seeded directly
  in SQLite; unrelated JSON files are not imported or modified. `--database`
  selects the same SQLite schema for the standalone server.
- `workspace.json` and `collab.json` remain supported explicit JSON documents
  for legacy profiles and tests; data sources and views live on the workspace,
  and webhook subscriptions and delivery records persist in the collaboration
  document behind the existing `CollabStore` port. No separate webhook file is
  introduced.
- SQLite stores workspace metadata in `workspace_meta`, normalized pages/blocks
  in `workspace_pages` and `workspace_blocks`, collaboration metadata in
  `collab`, page history revisions in `collab_versions`, desktop catalog state
  in `desktop_catalog`/`desktop_workspace_snapshots`, plus `accounts`,
  `sessions`, `api_tokens` and `rate_limits`. An empty server database imports
  JSON documents once (spec-039, spec-133, spec-286).

## Cluster publication records

SQLite and PostgreSQL store pending cluster document events in
`cluster_publications`. Each row has a storage sequence, a workspace ID, a
stable publication ID and an event payload. The transaction that changes the
document inserts the row. The event consumer removes it after the shared bus
accepts it (spec-428).

`cluster_mutations` stores accepted outcomes by workspace, member and mutation
ID. The outcome records the request fingerprint and both durable revisions.
The document write, publication record and optional outcome share a commit
(spec-429).

`cluster_crdt_documents` stores the authoritative complete Yrs document state
for each initialized page, keyed by workspace and page. The document state,
workspace snapshot, collaboration state, publication and optional outcome
commit together; local node documents are caches loaded from this table
(ADR-025, spec-461).

PostgreSQL schema migration v6 adds the shared multi-node tables:
`cluster_workspace_leases` (workspace owner, fencing token, expiry and mirrored
revision), `cluster_worker_leases` (job owner, generation and expiry),
`cluster_event_sequences` (per-workspace last sequence),
`cluster_events` (retained ordered event payloads with nullable unique
publication id) and `cluster_content_objects` (workspace-scoped upload bytes).
Multi-node startup can instead place upload bytes in a shared filesystem
directory through `ION_OF_NOTES_SHARED_CONTENT_DIR`; the database still stores
the upload metadata and workspace records (spec-472).

PostgreSQL schema migration v7 adds nullable `size_bytes` to
`cluster_content_objects` plus the `cluster_content_size_bytes` trigger that
maintains it on insert/update of `bytes` (spec-474). Pre-migration rows stay
`NULL` and length reads fall back to `octet_length(bytes)`; v6 nodes writing
only the original columns stay compatible. The migration is metadata-only and
does not rewrite existing content rows.

PostgreSQL schema migration v8 adds `cluster_event_publications`, mapping each
workspace/publication identity to its original event sequence independently of
retained `cluster_events` rows, so durable publication retries remain
idempotent after retention eviction (spec 481). Migration v9 backfills
identities for retained legacy events and the publisher discovers retained
rows written by older nodes; pending legacy rows whose event was evicted are
republished once under the same publication ID (spec 485). Migration v10 adds
`recorded_at_ms`; identities are pruned lazily beyond the configurable retry
horizon (default 7 days) while identities referenced by `cluster_publications`
are always protected (spec 494, ADR-026). Migration v11 adds `snapshot_sha256` to `collab_versions` (backfilled for
existing rows) so PostgreSQL validates retained collaboration history by
metadata + digest instead of transferring/parsing every stored snapshot
(spec 500). Migration v12 changes `cluster_event_publications.recorded_at_ms`
to default to PostgreSQL `clock_timestamp()` milliseconds and repairs zero
rows; migration v13 adds `cluster_event_publication_identity()`/trigger on
`cluster_events` INSERT so previous-schema writers still register identities;
migration v14 adds `cluster_event_publications_retention
(workspace_id, recorded_at_ms)` for batched pending-safe cleanup (specs
507-508, 512). Migration v15 adds `renewal_revision BIGINT NOT NULL DEFAULT 0`
to `cluster_worker_leases` (spec 539): `JobLease` carries this monotonic
operation identity scoped to an acquisition generation, claim/takeover starts
at 0 and each successful renewal increments it. Compensation/release matches
`job_id`, `owner`, `generation` and `renewal_revision`, so delayed cleanup from
an earlier failed renewal or release cannot clear a newer successful renewal.
Old writers omit the column and receive the default 0. A compensation that
cannot run within the bounded cleanup budget is classified as
`CleanupOutcome::Deferred`/`Uncertain`; token-specific workspace ownership that
fails immediate cleanup is retained in a bounded process-local deferred queue
(64 entries, deduplicated by workspace and token) for retry while the lease TTL
remains the final safeguard (specs 542-543). Migration v16 adds
`cluster_deferred_ownership_cleanups (workspace_id, node_id, token,
recorded_at_ms)` with primary key `(workspace_id, token)` and a recorded-at
index so deferred cleanup survives process restart; inserts deduplicate and
trim the durable queue to 64 entries, and successful retry removes the durable
row (spec 556). Periodic background `ClusterMaintenance` slices retry durable
cleanup and prune publication identities with a resumable workspace cursor
(spec 557).
`cluster_workspace_leases` stores the fencing token used by the
clustered write transaction; expected workspace and collaboration revision
rows are locked before validation, expiry is calculated in the ownership SQL
write and revalidated post-commit against authoritative time, and
`cluster_worker_leases` retain released rows with empty ownership so
generations are never reused with claim/renew expiry also checked at execution
and post-commit (specs 475-478, 485-490, 494, 505-506, 516). Ordinary clustered
page/block edits carry `ClusterWriteScope` so only affected rows are
read/written, structural edits use copy-on-write page diffs
(`WorkspaceChanges`) for changed/removed page IDs, and full explicit
replacements keep the full snapshot path (specs 493, 499). Publication
identity pruning also runs as a proactive startup sweep (spec 500).

`CollabState.membership_recoveries` stores durable cross-store reconciliation
records for membership removal, orphan account reassignment and old-session
cleanup (`MembershipRecovery`). They serialize with the collaboration document
and are removed after idempotent reconciliation succeeds (spec-463).

`CollabState.e2ee_devices` stores public signed device records (Ed25519 signing
key, X25519 HPKE key, self-signature, optional approval/revocation signatures
and timestamps) for E2EE identity verification; private keys live only in the
client credential store. Each record can carry an opaque HPKE `key_envelope`
sealing the workspace content key to that device's X25519 key with
workspace/member/device-bound AAD (spec 615). Device records also carry
`trusted_at`/`trusted_by`: the first device of a member is trusted on
enrollment, later approved devices remain pending until a code-confirmed
verification completes (spec 616). `CollabState.e2ee_verifications` stores
pending `DeviceVerificationChallenge` records (`challenge_id`, initiator/target
device ids, HPKE-sealed six-digit comparison code, timestamps for target ack,
initiator confirm and completion); completed challenges never grant trust
without the trusted initiator's signature. `CollabState.e2ee_recovery`
optionally stores one opaque recovery-key envelope plus update metadata (spec
605).

The desktop credential port holds a device-bound HPKE checkpoint of OpenMLS
provider entries and page group identifiers. This includes private material
for unconsumed KeyPackages and current groups. The server receives only
public KeyPackages and MLS wire messages.

E2EE page groups are OpenMLS MLS groups (RFC 9420) per page in client state;
the deterministic group id derives from workspace/page ids, credentials encode
`member_id:device_id`, and page sharing/revocation maps to MLS add/remove
commits that rotate the epoch exporter key. The server only stores public
device records and encrypted content; page visibility/writes follow existing
`Share` ACLs (spec 608).

Managed page groups add `CollabState.mls_pages` and `mls_packages`.
Each group keeps its epoch, explicit grants, admitted device IDs and the
ordered commits and Welcomes required for delivery. Owner-side revisions
and transition receipts are committed with the ciphertext page in
`CollabState.e2ee_pages`. The catalog compartments include both MLS maps. `MlsGroupState` also keeps bounded `save_receipts` (request id, signature, expected revision, epoch, confirmed revision) so repeated signed saves return their confirmation (spec 647).

`WorkspaceSettings.content_mode` is `conventional` by default or `e2ee` when
the workspace uses client-encrypted content. `CollabState.e2ee_pages` maps a
page id to `{page_id, blob, revision, updated_at, updated_by}` where `blob` is
an AES-256-GCM ciphertext envelope; the client derives per-page keys with
HKDF-SHA256 from a workspace key and stores device/page ciphertext locally via
`EncryptedLocalStore` (spec 606).

`EncryptedLocalStore` also stores encrypted history versions per page and
trusted sync heads privately; E2EE search/export helpers decrypt page records
only in memory on the client. Server-side webhook data is empty JSON in E2EE
mode (specs 609-610).

`CollabState.e2ee_sync` maps an E2EE page id to an append-only vector of
`EncryptedSyncUpdate` entries (`seq`, `key_epoch`, `author_device_id`, opaque
base64 payload, `previous_hash`, `entry_hash`, Ed25519 signature). Each entry
hashes a canonical workspace/page/sequence/epoch/author/payload/previous-hash
record and signs it with the author device; clients track trusted
`SyncHead {workspace_id, page_id, seq, entry_hash}` locally to reject rollback
and same-sequence equivocation (spec 609).

`CollabState.e2ee_attachments` maps an attachment id to
`{attachment_id, page_id?, encrypted, revision, updated_at, updated_by}`.
`encrypted` is a versioned chunked AES-256-GCM package: encrypted metadata
(filename/content type) plus independently authenticated chunks with nonces
derived from a random prefix and chunk index; keys derive from the page key via
HKDF-SHA256 and server responses contain no plaintext metadata (spec 607).

## Templates and onboarding

The starter template catalog (`src/templates.rs`) is pure data: each
`Template` has an id, a title, block blueprints and optional table rows.
`Template::to_page` builds a real `Page` with stable ids. The workspace stores
only the result (a normal page) plus `onboarding_completed` and
`workspace_purpose` in `WorkspaceSettings`; there is no separate template
entity in the document.


Page snapshots share block payloads until mutation. Editing a block detaches
that block's data while preserving the previous snapshot and the existing
JSON shape.

New history revisions hold an immutable page snapshot. The JSON string
inside the persisted `snapshot` field is encoded on demand. Revisions
loaded from earlier profiles keep their stored string.

PostgreSQL stores page history in normalized `collab_versions` rows (`page_id, version, title, actor, updated_at, snapshot`) with a unique `(page_id, version)` key; the `collab` JSON row keeps only metadata and non-history state. Legacy inline history migrates into rows on the next save, conflicts/duplicates are rejected atomically and retention pruning deletes rows in the same transaction (spec-366).

## Device navigation and assistant preferences

`desktop-preferences.json` holds startup and default destination choices,
the Enter behavior and the tray and login settings. The optional saved
tab lists contain page IDs in display order and the active index. Local
lists are scoped to the workspace ID. Remote lists and saved approval modes
are scoped to the endpoint origin, account and workspace when that account
is known. Session credentials use the dedicated credential store. Assistant
conversation history lives in memory.


Local catalogs persist inactive vault, recovery, device, verification, page, attachment, sync, MLS group and KeyPackage records by workspace ID in CollabState.inactive_encryption (spec 618). Existing single-workspace snapshots default to an empty map.

Spec 624 upgrades legacy persisted directories on read. Only the first record per member and workspace is eligible with valid self-enrollment, a device envelope, no approver or revocation, and both trust fields absent. Explicit null remains pending. Back up the profile before upgrading.

The initiator stores the comparison code and recipient public key together until removal. Final confirmation writes trusted status and, when present, the sealed legacy workspace key in one collaboration candidate.
