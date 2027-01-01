# API contract — ion-of-notes

This document is the reference for the **implemented** loopback API and the
**decided** production API. It separates the two on purpose:

> **Status note (2026-12-16):** the v1/v2 APIs, sessions/Bearer auth, SQLite
> (including normalized pages/blocks and incremental `collab_versions`),
> WebSocket/CRDT, account/password lifecycle, webhooks, the administrative portal and the
> Axum adapter are implemented. Optional PostgreSQL and Redis adapters exist
> behind features. Older "decided, not built" wording below is historical; see
> `docs/security/security-hardening.md`, `docs/security/authorization.md` and
> `docs/review-response.md` for current security and implementation status.

- **Implemented:** the in-process `WorkspaceApi`, optional `--serve` HTTP
  adapters for unversioned `/api/...` and versioned `/api/v2`, sessions and
  authorization middleware, SQLite/PostgreSQL/Redis adapters, WebSocket/CRDT
  and optional email notification delivery.
- **Deployment scope:** the shipped server runs single-node. See the
  [multi-node harness](operations/multi-node.md) and [Android tablet runtime](operations/android-release-readiness.md)
  for separate verification limits. External message queues and private
  CA/mTLS webhook setup remain out of scope.

Nothing here is a claim about the original product's private API. The
clean-room inventory is `docs/research/api-observations.md`.

### Personal account settings (v2)

- `GET /api/v2/auth/account` returns the caller's profile, active sessions and
  email notification availability and choice.
- `PATCH /api/v2/auth/account` accepts a preferred `name`, an
  `email_notifications` boolean, or an `avatar` string. The avatar contains
  Base64-encoded 32 × 32 RGBA pixels. An empty string removes it. Email
  requires an authenticated session.
- `POST /api/v2/auth/account/sessions` takes an optional `session_id` from the
  profile. An empty object revokes every other session.
- `DELETE /api/v2/auth/account` takes the caller's `email` to confirm.
  The workspace owner receives a conflict response.
- The WebSocket sends a live `comment_created` message with `page_id`,
  `comment_id` and `actor` to other members with read access to the page.

## 1. The seam

Every client request is a transport-neutral value:

```rust
pub struct ApiRequest {
    pub method: Method,                    // Get, Post, Put, Patch, Delete
    pub path: String,                      // "/api/pages/p-home?x=1"
    pub body: Option<String>,              // JSON text
    pub headers: BTreeMap<String, String>, // case-insensitive lookup
    pub client_ip: Option<String>,         // login rate-limit key
}

pub struct ApiResponse {
    pub status: u16,
    pub body: String,                      // JSON envelope or ApiError
    pub request_id: Option<String>,        // v2 request id
}
```

`WorkspaceApi` has one method:

```rust
pub trait WorkspaceApi {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse;
}
```

```mermaid
flowchart LR
    UI[UI] --> C[Client]
    C -->|ApiRequest| A{WorkspaceApi}
    A -->|in-process| S[WorkspaceServer]
    A -->|loopback HTTP| H[HTTP adapter]
    H --> S
    S -->|ApiResponse| A
    A --> C
    C --> UI
```

The client never depends on HTTP; the loopback adapter never contains business
rules. A future remote client is another `WorkspaceApi` implementation.

## 2. Envelope and status codes

Every JSON body is:

```json
{ "data": <value or null>, "error": null }
```

or, on failure:

```json
{ "data": null, "error": "message" }
```

| Status | Meaning in this API |
| ------ | ------------------- |
| `200` | Success with data |
| `201` | Resource created (`POST /api/pages`, `POST /api/members`) |
| `400` | Invalid JSON, missing body, empty title/name/email, unknown parent |
| `404` | Unknown route, unknown page, delete of a missing page |
| `500` | Storage failure while persisting workspace or collaboration state |

`401` and `403` are produced by the **v2 foundation** (missing/invalid token,
missing capability); v1 has no auth middleware and does not produce them. The
v2 operational contract adds `409 conflict_error`, `429 rate_limited`,
`503 service_unavailable` and `529 service_overload`; see §8.8,
`docs/research/public-api-analysis.md` §3 and spec-037.

## 3. Implemented routes

| Method | Path | Request body | Success response | Notes |
| ------ | ---- | ------------ | ---------------- | ----- |
| `GET` | `/health` | — | `"ok"` | Liveness probe |
| `GET` | `/`, `/account`, `/admin`, `/download`, `/auth/verify-email`, `/auth/reset-password`, `/invite` | — | HTML | Minimal administrative portal (specs 0665–0666) |
| `GET` | `/portal.js` / `/portal.css` | — | script/style | Portal assets, same-origin CSP |
| `GET` | `/app` | — | redirect | Temporary alias redirecting to `/admin`; web editor retired (spec 0667) |
| `GET` | `/api/workspace` | — | `Workspace` | Full snapshot |
| `PUT` | `/api/workspace` | `Workspace` | `Workspace` | Structural/settings replace; same-workspace `version` must equal the current server revision (stale returns `400`); records versions for changed pages, then one `Replace` change |
| `GET` | `/api/pages` | — | `Vec<PageSummary>` | Sidebar/list view |
| `POST` | `/api/pages` | `PageDraft` | `Page` (`201`) | Title must be non-empty; parent must exist; default icon `"P"` |
| `GET` | `/api/pages/{id}` | — | `Page` | `404` when missing |
| `PATCH` | `/api/pages/{id}` | `Page` | `Page` | The id in the path wins; records a version and an `Update` change |
| `POST` | `/api/pages/{id}/duplicate` | — | `Page` (`201`) | Incremental duplicate with fresh block/row identities (spec 0767) |
| `POST` | `/api/pages/{id}/trash` | — | `Vec<String>` | Soft-trash subtree and remove parent markers (spec 0768) |
| `POST` | `/api/pages/{id}/restore` | — | `Vec<String>` | Restore trashed subtree (spec 0768) |
| `POST` | `/api/pages/reorder` | `{ids}` | `Vec<String>` | Exact page-order permutation command (spec 0767) |
| `DELETE` | `/api/pages/{id}` | — | `Vec<String>` | Removes the subtree and returns removed ids |
| `GET` | `/api/pages/{id}/versions` | — | `Vec<PageVersion>` | Newest first; at most 50 per page |
| `GET` | `/api/search?q=` | — | `Vec<SearchResult>` | Ranked, case-insensitive |
| `GET` | `/api/members` | — | `Vec<Member>` | People directory |
| `POST` | `/api/members` | `MemberDraft` | `Member` (`201`) | Name and email must be non-empty |
| `GET` | `/api/shares?page=` | — | `Vec<Share>` | All shares, or page-specific plus general |
| `PUT` | `/api/shares` | `Share` | `Share` | Upsert by `(page_id, subject)` |
| `GET` | `/api/sync?since=` | — | `SyncBatch` | Changes with `seq > since`, plus cursor |
| `GET` | `/api/export` | — | `Vec<ExportFile>` | Markdown page tree, People folder, CSV |
| `GET` | `/api/realtime` | — | `RealtimeContract` | Socket URL, messages, resume and staged CRDT description |
| `GET` | `/ws/workspace/{id}?ticket=&since=` | WebSocket upgrade | `ServerMessage` frames | Real-time change feed, presence and ping/pong |

Unknown routes return `404` with an error envelope. Malformed JSON returns
`400`. A failing store returns `500`; it is never reported as success.

### 3.1 `PATCH` vs `PUT`

```mermaid
flowchart TD
    EDIT[Workspace changed] --> DIFF[PageDiff]
    DIFF -->|empty| NONE[No request]
    DIFF -->|only page bodies changed| PATCH["PATCH /api/pages/{id} per page"]
    DIFF -->|added, removed, reordered, settings, name| PUT["PUT /api/workspace"]
    PATCH --> OK[200 Page]
    PUT --> OK2[200 Workspace]
```

The UI computes the diff against `last_committed`, debounces for 250 ms, and
force-flushes on page/tab switch, reload, reset, new/delete page, version
restore, settings change and window close.

## 4. DTOs

All DTOs are serde structs/enums in the matching `crates/ion-model/src/*` module and in `src/collab.rs`.

| DTO | Fields |
| --- | ------ |
| `Workspace` | `name`, `pages`, `version`, `settings` |
| `Page` | `id`, `title`, `icon`, `parent`, `favorite`, `locked`, `available_offline`, `show_toc`, `discussions`, `inline_comments`, `archived`, `comments`, `blocks`, `rows`, `updated_at` |
| `Block` | `id`, `kind`, `text`, `checked`, `collapsed` |
| `TableRow` | `id`, `name`, `status`, `assignee`, `due` |
| `Comment` | `id`, `author`, `text`, `created_at` |
| `PageDraft` | `title`, `icon`, `parent` |
| `PageSummary` | `id`, `title`, `icon`, `parent`, `favorite` |
| `SearchResult` | `page_id`, `page_title`, `snippet`, `score` |
| `Member` | `id`, `name`, `email`, `role` |
| `MemberDraft` | `name`, `email`, `role` |
| `Share` | `page_id`, `subject`, `access` |
| `Change` | `seq`, `page_id`, `op`, `actor` |
| `PageVersion` | `version`, `page_id`, `title`, `actor`, `updated_at`, `snapshot` |
| `SyncBatch` | `cursor`, `changes`, `oldest_seq`, `reset_required` |
| `RealtimeEvent` | `kind`, `page_id`, `actor`, `payload` |
| `RealtimeContract` | `transport`, `channel`, `events`, `conflict_resolution`, `resume`, `messages` |
| `ServerMessage` | `ready`, `resync`, `change`, `presence`, `crdt_sync`, `crdt_update`, `crdt_reset`, `awareness`, `pong`, `error` (tagged by `type`) |
| `ClientMessage` | `ping`, `crdt_sync` (`generation?`), `crdt_update` (`generation?`), `awareness` |
| `Awareness` | `session_id`, `member_id`, `name`, `color`, `page_id`, `block_id`, `index`, `selection_end` |
| `PresenceMember` | `session_id`, `member_id`, `name`, `state` |
| `ExportFile` | `path`, `content` |

Enums: `Role { Owner, Member, Guest }`, `Access { Full, Edit, View, None }`,
`ChangeOp { Create, Update, Delete, Replace }`,
`RealtimeKind { Presence, Edit, Awareness, Sync }`,
`BlockKind { Paragraph, Heading1, Heading2, Heading3, Bulleted, Numbered, Todo, Quote, Callout, Code, Divider }`.

## 5. Client surface

`Client<A: WorkspaceApi>` is the only data access the UI may use. Its methods
mirror the routes:

```text
workspace, replace_workspace, list_pages, get_page, create_page,
update_page, delete_page, search, page_versions,
list_members, invite_member, list_shares, set_share,
changes_since, export_tree, realtime_contract
```

Errors are explicit:

| Variant | Meaning |
| ------- | ------- |
| `ClientError::Http(u16)` | Non-success status |
| `ClientError::Decode(String)` | Success status but malformed JSON |
| `ClientError::Encode(String)` | Request body could not be serialized |

No method uses `unwrap_or_default()` on a serialization result.

`Client::with_token(api, token)` adds the v2 headers. The v2 surface mirrors
the v1 methods with a `_v2` suffix (`workspace_v2`, `create_page_v2`,
`get_page_v2`, `update_page_v2`, `delete_page_v2`, `list_members_v2`,
`invite_member_v2`, `list_shares_v2`, `set_share_v2`, `sync_v2`,
`export_tree_v2`, `realtime_contract_v2`). A v2 failure is
`ClientError::Api(Box<ApiError>)`; a missing token is
`ClientError::MissingToken`.

Paged methods return one `ListResponse<T>`: `list_pages_page_v2`,
`search_page_v2`, `list_members_page_v2`, `list_shares_page_v2`,
`sync_page_v2` and `page_versions_page_v2`. The unsuffixed list helpers follow
cursors to the end with a termination guard.

Block methods: `get_block_v2`, `list_block_children_v2`,
`list_block_children_page_v2`, `append_block_children_v2`, `update_block_v2`
and `delete_block_v2`.

Database/data-source methods: `list_databases_v2`, `create_database_v2`,
`get_database_v2`, `update_database_v2`, `delete_database_v2`,
`list_data_sources_v2`, `create_data_source_v2`, `get_data_source_v2`,
`update_data_source_v2`, `query_data_source_v2`,
`query_data_source_page_v2`, `page_property_items_v2` and
`page_property_items_page_v2`.

View methods: `list_views_v2`, `create_view_v2`, `get_view_v2`,
`update_view_v2`, `delete_view_v2` and `query_view_v2`.

Comment/user/file methods: `list_comments_v2`/`list_comments_page_v2`,
`create_comment_v2`, `get_comment_v2`, `update_comment_v2`,
`update_comment_state_v2` (resolve/read/mute/reaction/edit),
`delete_comment_v2`, `list_users_v2`, `get_user_v2`,
`create_file_upload_v2`, `send_file_upload_v2`, `complete_file_upload_v2`,
`get_file_upload_v2`, `list_file_uploads_v2` and
`list_file_uploads_page_v2`.

## 6. HTTP adapter

- Transport: Axum/Tokio/Tower over `std::net::TcpListener` for the loopback
  `serve_on` path and `--serve`; one router serves both.
- Request parsing, header/body limits and response formatting are Axum's
  (bounded body cap, structured envelopes, `Content-Type: application/json;
  charset=utf-8`, `X-Request-Id`, `Retry-After`).
- Snapshot reads release the server mutex before serializing the projection.
  The video endpoint reads the complete object under the guard before
  selecting a byte range. A partial response can still require a full read.
- Binds to the address given to `--serve` (use `127.0.0.1:8787` locally).

```mermaid
sequenceDiagram
    participant C as Client
    participant A as Axum router
    participant S as WorkspaceServer
    C->>A: HTTP request
    A->>S: ApiRequest
    S->>S: handle + persist
    S-->>A: ApiResponse
    A-->>C: HTTP/1.1 status + JSON envelope
```

## 7. Decided production API (ADR-003)

This is the target shape; it is **not** served by the current build.

| Method | Path | Purpose |
| ------ | ---- | ------- |
| `GET` | `/health` | Liveness |
| `POST` | `/api/v1/session` | Sign in (`{email,password}` → `{token,member}`) |
| `GET` | `/api/v1/workspace` | Full snapshot (cold start) |
| `PUT` | `/api/v1/workspace` | Replace snapshot |
| `GET` / `POST` | `/api/v1/pages` | List summaries / create |
| `GET` / `PATCH` / `DELETE` | `/api/v1/pages/{id}` | Read / update / delete subtree |
| `GET` | `/api/v1/pages/{id}/versions` | Version history |
| `GET` | `/api/v1/search?q=` | Ranked search |
| `GET` / `POST` | `/api/v1/members` | Directory / invite |
| `GET` / `PUT` | `/api/v1/shares` | Read / set permission |
| `GET` | `/api/v1/sync?since=` | Versioned changes after a cursor |
| `GET` | `/api/v1/export` | Workspace export tree |
| `GET` | `/api/v1/realtime` | Discover the real-time contract |

Clustered requests that require a current projection can return `503` while
the node catches up to the shared event log. The affected operation may be
retried after the node applies the remaining events (spec-426).

Clustered `PUT /api/workspace` preserves the active workspace ID and advances
its server revision when replacing the content. The revision supplied in the
body describes the imported snapshot (spec-427). For an ordinary replacement
of the active workspace id, `PUT /api/workspace` and `PUT /api/v2/workspace`
require both `workspace.version` and `workspace.revision_digest` to match the
current content base; a stale snapshot returns `400` without removing pages
(specs 0756 and 0761). Replacing a different workspace id remains the explicit
catalog switch path. Explicit desktop `WorkspaceSnapshotSubmission` calls
require `expected_revision == workspace.version`, matching content digest, a
non-empty `operation_id`, and replay/conflict-check that operation id through
the same durable mutation outcome transaction as the snapshot without another
workspace revision bump (specs 0756 and 0762). A failed snapshot/outcome write
leaves neither effect nor replay receipt durable.

v2 writes (workspace, pages, blocks, databases, data sources, views,
comments, shares, templates, media uploads, E2EE/MLS and CRDT update) carry an
optional `Idempotency-Key` UUID; the client attaches one automatically to every
non-GET v2 request. The response to the first accepted write keeps its normal
shape. Repeating its method, URL and payload with the same key and member
returns the stored response with `mutation_id` and `workspace_revision` added
to object data (cluster replays use `200`), without executing the write again.
A different request with the same key and member returns `409 conflict`.
Page creation records the original response in the same transaction as the
new page. If the separate response receipt is unavailable, the transaction
outcome supplies the original page, including after a later edit. A committed
outcome without an original response returns `410 mutation_response_unavailable`
with the mutation ID and committed revisions in `additional_data`. Outcomes that
record a created resource also expose `resource_kind`, `resource_id` and
`committed_revision`; typed clients surface this as
`ClientError::CommittedWithoutResponse`, retain the original idempotency key
across retries of the same pending intent, and recover comments by their exact
resource identity without creating a second resource (specs 0728 and 0734).
Legacy outcomes without resource identity stay ambiguous and are not matched by
comment text or attachment presence. Successful reconciliation completes the
pending intent so a later identical submission is a new operation (spec 0735).
A replayed response is a historical receipt: typed clients detect the replay
marker and refetch mutable comment projections instead of overwriting newer
state with the stored DTO (spec 0757); the pending intent is completed only
after the refresh succeeds and a refresh outage keeps it retryable (spec 0764).
Composite comment submissions retain stable upload create/complete operation
ids, the original send fingerprint and immutable attachment cache
identity/digest/length so reconstructed clients replay committed upload stages
and changed local files create new uploads instead of reusing old bytes (specs
0758, 0759 and 0763).
Authentication still applies on every retry. Responses are stored in memory
and durably in the existing `cluster_mutations` table for SQLite/PostgreSQL so
another endpoint or a restart can replay them (specs 0429 and 0681). The
in-memory cache is bounded by default to 1024 entries / 8 MiB with a 24-hour
retention window. Individual responses that exceed the byte budget bypass the
response cache. Servers without a durable mutation store retain up to
16,384 committed identities through that window independently of response
eviction. When the ledger is full, a new keyed write returns `529` until
an identity expires. Replays of evicted responses receive the committed
outcome or a fingerprint conflict. Durable HTTP receipts and outcomes share
the same acceptance timestamp. The server prunes both after the configured
window, and caches preserve that deadline. Pending cluster publications keep
the workspace's committed outcomes available for reconciliation until the
publication queue clears. WebSocket CRDT outcomes follow their own lifecycle
(specs 0702 and 0720). Deployment can configure
`ION_OF_NOTES_IDEMPOTENCY_CACHE_ENTRIES`,
`ION_OF_NOTES_IDEMPOTENCY_CACHE_BYTES` and
`ION_OF_NOTES_IDEMPOTENCY_RETENTION_SECS`; retries older than the retention
window are treated as new operations after any pending publication has cleared.
The remote transport only fails over on
transport errors or 502/503/504 for GET requests or mutations carrying an
idempotency key.
| `WS` | `/ws/workspace/{id}?ticket=` | Real-time co-editing frames |

### 7.1 Auth and permissions (decided)

- Own email/password accounts; short-lived session token.
- `Authorization: Bearer <token>`.
- `401` for missing/invalid token; `403` for a valid token without permission.
  A session-store failure is `503 service_unavailable`, so a transient database
  problem is not reported as a bad token.
- Auth is a transport-adapter concern, never a domain rule.
- `Access::Full`/`Edit` can write; `View`/`None` cannot.

### 7.2 Sync and real-time (decided)

- Cold start: full workspace snapshot.
- Incremental: every mutation appends `Change { seq, page_id, op, actor }`.
- Client polls `GET /api/v1/sync?since=<cursor>`; an up-to-date client gets an
  empty batch. A cursor older than the retained window gets
  `reset_required: true` with `oldest_seq`, meaning "download a full snapshot".
- Real-time: WebSocket `wss`, channel `/ws/workspace/{id}?ticket=`, frames of
  `RealtimeEvent`. `ready` repeats `reset_required`; a lagged receiver gets
  `resync` and the socket closes so the client reconnects with cursor 0.
- One socket may send 120 messages per 10 seconds; beyond that it receives
  `rate_limited` and closes.
- Conflict resolution: CRDT per block (Yrs/automerge-style); presence and
  awareness are ephemeral.

```mermaid
sequenceDiagram
    participant C as Desktop client
    participant R as REST /api/v1
    participant W as WebSocket
    participant D as PostgreSQL
    C->>R: POST /session
    R-->>C: token + member
    C->>R: GET /workspace
    R-->>C: snapshot
    C->>W: connect /ws/workspace/id
    C->>W: Edit frame
    W->>D: merge CRDT, persist snapshot
    W-->>C: Sync frame + cursor
    C->>R: GET /sync?since=cursor
    R-->>C: SyncBatch
```

### 7.3 Implementation status

| Capability | Current implementation |
| --- | --- |
| Pages, members, shares, history and search | In-process or Axum HTTP, with legacy `/api/...` and versioned `/api/v2/...` routes |
| Authentication | Argon2id, bearer sessions and invite-first registration on authenticated servers |
| Realtime | WebSocket change feed and Yrs page updates. See [cluster limits](operations/multi-node.md). |
| Storage | JSON for local workspaces, SQLite and optional PostgreSQL. Redis supports shared rate limits. |
| Lists | V2 cursor pagination and resource-specific filters. Legacy snapshots remain available. |

## 8. Public API alignment (v2 foundation implemented)

The B4 review of the public Notion API (`docs/research/public-api-analysis.md`,
ADR-006) found patterns we should adopt without cloning the service. The
**foundation** is implemented in `/api/v2` (spec-030); the current `/api/...`
v1 routes stay stable.

### 8.1 v2 foundation (implemented)

- Required header: `Ion-Of-Notes-Version: 2026-11-08`.
- Auth: `Authorization: Bearer <token>`; the local demo owner token is
  `owner-token`. Connections live in memory and the owner connection is
  recreated on startup; a production deployment replaces this with self-hosted
  sessions.
- Every v2 response carries a request ID in `ApiResponse.request_id` and the
  `X-Request-Id` HTTP header; the same ID is appended to the in-memory request
  log.
- Errors are a structured `ApiError` body:
  `{object:"error",status,code,message,request_id,additional_data?}`. Stable
  codes include `missing_version`, `unsupported_version`, `invalid_json`,
  `validation_error`, `invalid_cursor`, `unauthorized`, `restricted_resource`,
  `object_not_found`, `internal_server_error`, `rate_limited`,
  `service_overload`, `service_unavailable` and `conflict_error`.
- Capabilities: read/update/insert content, read/insert comments and user-info
  levels. The content routes enforce read/update/insert separately.
- Success bodies use the existing `{data,error}` envelope for v1-compatible
  routes; v2 list routes return `ListResponse<T>`.
- The v2 routes mirror the v1 use cases for workspace, pages, versions, search,
  members, shares, sync, export and realtime; v1 keeps its envelope and routes
  and applies the same authorization filters and owner checks.

### 8.1.1 HTTP transport (implemented, spec-038)

- `--serve` and `serve_on` use an Axum/Tokio/Tower adapter behind the same
  `WorkspaceApi` seam; the legacy hand-written parser/formatter was removed
  (spec-378).
- Responses carry `Content-Type: application/json; charset=utf-8`,
  `X-Request-Id` when the core produced one, and `Retry-After` for
  `429`/`503`/`529` from `additional_data.retry_after`.
- Transport body caps are route-specific: JSON contract requests use 6 MB at
  the transport and then the v2 500 KB check (`400 validation_error`); binary
  media routes use their media policy (video 50 MiB, images 5 MB, attachments
  5 MB) and bypass JSON validation/lossy string conversion (spec-411).
- Ctrl+C triggers graceful shutdown.
- `--database <path>` selects the SQLite adapter; without it the server uses
  the JSON documents. An empty database imports the existing JSON documents.

### 8.1.2 v2 authentication (implemented, spec-039)

- `GET /api/v2/templates?q=` lists workspace custom templates filtered by
  name/description/title. `POST /api/v2/templates` takes
  `{name, description?, page_id}` and snapshots a page (write access required,
  name 1–100 printable chars) into a workspace template. `POST
  /api/v2/templates/{id}/apply` creates a fresh page with regenerated block ids
  and records a page version; `DELETE /api/v2/templates/{id}` removes the
  template. Templates persist in workspace settings and are included in
  workspace snapshots.
- `POST /api/v2/pages/{id}/move` with `{parent: string|null}` moves a page
  (and its subtree) under the destination or root. Source and destination
  write access are required; self/descendant cycles and unknown destinations
  return `400 validation_error`; the move records a version and bumps the
  workspace version.
- `POST /api/v2/members/invitations` takes `{email, role, message?}`; the
  optional inviter message is limited to 1000 characters, control characters
  are rejected, line endings are normalized and the message is included in the
  invitation email body (or reported as queued/not queued).
- `POST /api/v2/auth/login` takes `{email, password}` and returns
  `{token, expires_at, member_id, email, name}`. The raw `sess_<uuid>` token is
  returned once.
- `POST /api/v2/auth/register` claims an invited member email with
  `{email, password, invite_token}` and returns a session. Unknown emails and
  invalid/expired tokens are 403, an existing account is 409, and the password
  needs 8+ characters (spec-152, spec-155). The owner issues the single-use
  token with `POST /api/v2/members/{id}/invite`. The People invitation route
  can also issue tokens.
- `POST /api/v2/auth/password` takes `{current_password, new_password}`, revokes
  every session for the member and returns a fresh session.
- `POST /api/v2/auth/reset` is owner-only: `{email, new_password}` resets the
  member's password and revokes their sessions.
- `POST /api/v2/auth/password/forgot` takes `{email}` and always returns
  `{status:"requested"}` without enumerating accounts. When an account exists
  and email delivery is configured, a single-use reset token link is emailed.
  Requests are rate-limited per address.
- `POST /api/v2/auth/password/reset` takes `{token, new_password}`, consumes
  the unexpired single-use token, replaces the password hash and revokes every
  session for the account. Invalid, expired, reused or wrong-purpose tokens
  return `400 validation_error`.
- `POST /api/v2/auth/verify-email` takes `{token}` and marks the account's
  email verified; verification tokens are issued on invite registration and
  expire after 24 hours. Reset tokens expire after 60 minutes.
- `GET /api/v2/media/blob/{id}` streams a validated video blob to an
  authenticated reader with `Accept-Ranges` and HTTP `Range` support
  (`200`/`206`/`416`), safe MIME/Disposition headers and no transcoding
  (ADR-021). Browser `<video>` playback may use a short-lived reusable
  blob-bound ticket from `POST /api/v2/media/blob/{id}/ticket` via `?ticket=`;
  tickets expire after 120 seconds, are bound to the member/page access and
  are invalidated on logout/password change.
- Desktop workers use `Client::download_video` through `MediaTransport`. The
  in-process and HTTP adapters both enforce workspace read access and use the
  upload byte limit. The HTTP client accepts a complete MP4 or WebM response
  and reports authentication, missing content and invalid responses as client
  errors. It consumes video bytes directly.
- `GET /api/v2/media/video?page_id={id}` lists validated videos for a readable
  page (metadata and `stream_url` only). The desktop page actions menu opens
  the video viewer, uploads via the shared endpoint and opens a validated blob
  with the OS media handler (staged temp copy; never a caller path).
- `POST /api/v2/media/video` accepts raw MP4 (H.264/AAC) or WebM
  (VP8/VP9/Opus) bytes up to 50 MB, validates the container signature without
  decoding, stores the blob in the workspace upload directory with a canonical
  name and returns `id`, `name`, `mime`, `extension`, `size`, `stream_url`
  and the persisted `FileUpload` in `file_upload`. Video bytes live in blob
  storage. The desktop applies the authoritative record to its projection and
  uses `GET /api/v2/file_uploads/{id}` when an older server returns only the
  receipt. A failed metadata read preserves the accepted upload. Invalid
  input, oversized data or quota exhaustion returns `400 validation_error`.
- `GET /api/v2/media/{id}` returns the stored workspace image asset (including
  its base64 data) to a signed-in reader.
- `POST /api/v2/media` accepts raw image
  bytes (up to 5 MB, within the
  dedicated transport body cap), validates/normalizes them through the shared
  media policy and stores a workspace asset. Optional query parameters are
  `page_id` (write authorization + canonical naming), `kind` and
  `max_dimension`; it returns the asset id, canonical name, MIME, extension,
  dimensions, byte size and kind. Invalid/unsafe/oversized input and exhausted
  upload quota return `400 validation_error`.
- `POST /api/v2/auth/logout` revokes the current session.
- `GET /api/v2/auth/session` returns the current member and expiry.
- `GET /api/v2/auth/tokens` lists the caller's scoped integration tokens
  without raw tokens or hashes.
- `POST /api/v2/auth/tokens` takes `{name, scopes, expires_in_days?}` and
  returns the raw `ion_tok_...` token exactly once. Supported scopes are
  `content:read`, `content:write`, `comments:read`, `comments:write`,
  `users:read` and `users:email`; capabilities are intersected with the
  member's role.
- `DELETE /api/v2/auth/tokens/{id}` revokes one of the caller's tokens.
  Tokens cannot manage tokens and expired/revoked tokens are rejected.
- `GET /api/v2/e2ee/devices` lists public signed E2EE device records
  (`workspace_id`, `member_id`, `device_id`, `label`, `signing_key`, `hpke_key`,
  `self_signature`, approval/revocation metadata and optional opaque
  `key_envelope`, and `trusted_at`/`trusted_by`). `POST /api/v2/e2ee/devices`
  validates the device self-signature and optional HPKE envelope structure, and,
  after a member has an active device, requires an approval signature by an
  active device of that member; duplicate ids return `409 conflict`. The
  envelope seals the workspace content key to the device's public HPKE key; the
  server never sees the key. The first device of a member is trusted on
  enrollment; later approved devices remain pending until code verification.
  `DELETE /api/v2/e2ee/devices/{id}` accepts `{signed_by, signature}` and
  revokes only when signed by another active device of the member. No private
  key ever reaches the server. `GET /api/v2/e2ee/devices/{id}/revocation-impact`
  returns `{device_id, affected_pages, auto_updatable_pages,
  pages_losing_last_administrator}` for a device of the authenticated member;
  it is diagnostic and never blocks an emergency revocation.
- `GET /api/v2/e2ee/verifications` lists pending code-confirmed device
  verification challenges for the authenticated member. `POST
  /api/v2/e2ee/verifications` accepts `{challenge_id, initiator_device_id,
  target_device_id, code_envelope, signature}` from an active trusted initiator
  for an active pending target; it validates the HPKE envelope and signature,
  stores only the sealed six-digit code envelope (the server never sees the
  code) and returns the challenge. `POST
  /api/v2/e2ee/verifications/{id}/ack` accepts `{device_id, signature}` from the
  target device after it decrypts and displays the code; `POST
  /api/v2/e2ee/verifications/{id}/confirm` accepts the trusted initiator's
  signature after the target acknowledgement and marks the target trusted
  (`trusted_at`, `trusted_by`), returning `{challenge, device}`. Unknown ids
  `404`, duplicate challenge ids/already-completed acknowledgements `409`,
  untrusted initiators/invalid signatures/revoked devices `400`.
- `GET /api/v2/e2ee/mode` returns `{"mode":"conventional"|"e2ee"}`.
  `PUT /api/v2/e2ee/mode` (owner) switches an empty workspace to `e2ee`, or
  switches back only after all encrypted pages are deleted; otherwise `400`.
  In E2EE mode plaintext content routes (`/workspace`, pages, blocks, search,
  export, databases, data sources, views, comments, templates, CRDT/sync,
  uploads, media) return `400 validation_error`.
- In E2EE mode webhook event `data` is forced to `{}` (metadata-only) even if
  an event path would otherwise carry content; encrypted page updates emit only
  metadata events. Local search, history, export and Ollama/local AI run on the
  client after decryption; server-side AI is disabled without explicit
  plaintext disclosure.
- `GET /api/v2/e2ee/catalog?since=<cursor>` returns `{cursor, reset_required,
  changed_pages, mls_pages, removed_pages}` for incremental encrypted page
  synchronization (spec 0660). A valid cursor with no changes returns empty
  arrays; page-only changes return only changed/removed records; directory,
  membership, device or package changes return `reset_required: true` so the
  client performs the full recovery refresh. Out-of-range or evicted cursors
  also reset.
- `GET /api/v2/e2ee/pages` lists client-encrypted page records (`page_id`,
  `blob`, `revision`, `updated_at`, `updated_by`). `GET /api/v2/e2ee/pages/{id}`
  returns one or `404`; `PUT` accepts `{blob, expected_revision?}`, validates
  only blob structure and returns `409` on stale expected revision; `DELETE`
  removes it. The server never sees page plaintext or content keys.
- `GET /api/v2/e2ee/recovery` returns `{envelope, updated_at, updated_by}` or
  `404`; `PUT` validates only the opaque envelope structure; `DELETE` removes
  the record. The recovery key never leaves the client.
- Passwords are Argon2id PHC strings; only the SHA-256 hash of a session token
  is stored. Sessions last 30 days and survive a server restart.
- The demo `owner-token` remains available when no auth store is configured
  (desktop/tests). In that mode v2 requests may also omit `Authorization` and
  resolve the in-process owner. The SQLite server seeds the owner account from
  `ION_OF_NOTES_OWNER_PASSWORD` (development default documented in ADR-008) and
  requires a session bearer token.

#### Workspace People (spec-214)

- `POST /api/v2/members/invitations` accepts `{email, role, message?}`.
  The response contains `{member, token, expires_at, email_queued}`. A token is
  issued for a person who still needs to register on an authenticated server.
  `email_queued` indicates that the server accepted the email for delivery.
- `PATCH /api/v2/members/{id}` accepts `{role}` and returns the updated member.
  Assignable role values are `Admin`, `Member`, and `Guest`.
- `DELETE /api/v2/members/{id}` removes a guest, their grants and invitations,
  and revokes their sessions. It returns `"removed"` in the response envelope.
- Owners manage all assignable roles. Administrators manage members and guests.

### 8.1.3 WebSocket change feed (implemented, spec-040)

- Connect to `GET /ws/workspace/{workspace_id}?ticket=<ticket>&since=<seq>`.
  The `Authorization: Bearer` header is also accepted.
- The socket must match the server workspace; missing/invalid tokens fail with
  `401`, a wrong workspace with `404`.
- Server messages are JSON text frames tagged by `type`:
  `ready {workspace_id,session_id,seq,reset_required}`, `resync {reason}`,
  `change {change}`,
  `presence {members}`, `pong`, `error {code,message}`.
- `?since=<seq>` replays every change with a greater sequence before live
  events. Reconnect with the last seen `seq`.
- The client may send `{"type":"ping"}`; the server replies `pong`.
- Every successful `WorkspaceServer::write` publishes a `change` after the
  persist succeeds.
- `POST /api/v2/crdt/sync` takes `{page_id, state_vector?, generation?}`
  (state vector base64) and returns
  `{update, state_vector, generation, reset_required}`; `POST
  /api/v2/crdt/update` takes `{page_id, update, actor?, generation?}` and
  returns `{update, generation, reset_required}`. Both are used by remote
  clients; WebSocket `crdt_sync` carries optional `generation` and returns
  `generation`/`reset_required`; `crdt_update` carries optional `generation`;
  `crdt_reset {page_id, update, generation}` broadcasts a compact checkpoint
  full snapshot that clients must apply after clearing their local document.
  A supplied generation that differs from the authoritative checkpoint
  generation is rejected with `crdt_error`/`400 validation_error`; the desktop
  client treats that as a reset trigger, fetches a detailed sync snapshot and
  rebases local block text edits onto the new generation before retrying.
- Yrs merges the page title and `block:<id>` text, plus the `structure`,
  `properties` and `rows` maps:
  - `structure`: block id → `{ parent_id, position, block }`;
  - `properties`: property key → serialized `PageProperty`;
  - `rows`: `data_source_id/row_id` → `{ data_source_id, page, deleted }`.
  The server projects the merged text/structure/properties/rows into the
  durable snapshot. The desktop plans structure/property/row changes into these
  maps; title, page flags and data-source schema still use REST, which resets
  the page's CRDT document after a write.
- Local CRDT history is in memory and re-seeds from the page snapshot after a
  restart; clustered mode persists authoritative CRDT documents (including
  compact checkpoint generations) and replicates reset states.
- `awareness { awareness }` carries `session_id`, `member_id`, `name`, `color`,
  `page_id`, `block_id`, `index` and `selection_end`; the hub broadcasts the
  current list. The desktop uses the in-process hub directly and filters its own
  session; the WebSocket transport accepts the same message.

| Concern | v1 today | v2 target | Spec | Status |
| ------- | -------- | --------- | ---- | ------ |
| Versioning | none | required `Ion-Of-Notes-Version` header | 030 | **implemented** |
| Errors | `{data,error}` string | `object:"error"` + `status`/`code`/`message`/`request_id`/`additional_data` | 030 | **implemented** |
| Capabilities | `Role` + `Access` | read/update/insert content, comments, user-info | 030 | **foundation implemented** |
| Pagination | full arrays | `ListResponse<T>` with opaque cursors | 031 | **implemented** |
| Blocks | flat text | rich text + metadata + children + block endpoints | 032 | **implemented** |
| Page | title/icon/parent/blocks/rows | properties, icon, cover, parent, in_trash, url | 032/033 | planned |
| Properties | `TableRow` (4 strings) | property schema + typed values + property items | 033 | **implemented** |
| Database | inline rows | database container + data sources | 033 | **implemented** |
| Views | table/board | view object + filters/sorts/configuration | 034 | **implemented** |
| Comments | page plain text | page/block, rich text, discussions, attachments | 035 | **implemented** |
| Users | `Member` | person/bot, profile, workspace limits | 035 | **implemented** |
| Files | none | file/file_upload/external + lifecycle | 035 | **implemented** |
| Webhooks | none | subscriptions, verification, HMAC, retries | 036 | **implemented** |
| Limits | none | rate/size/block limits, 429/529/503 guidance | 037 | **implemented** |

Implemented v2 routes:

| Method | Path | Required capability |
| ------ | ---- | ------------------- |
| `POST` | `/api/v2/auth/login` | none (version header only) |
| `POST` | `/api/v2/auth/register` | none (version header only) |
| `POST` | `/api/v2/auth/password/forgot` | none (version header only) |
| `POST` | `/api/v2/auth/password/reset` | none (version header only) |
| `POST` | `/api/v2/auth/verify-email` | none (version header only) |
| `POST` | `/api/v2/members/{id}/invite` | insert content (owner only) |
| `POST` | `/api/v2/auth/password` | read content |
| `POST` | `/api/v2/auth/reset` | update content (owner only) |
| `POST` | `/api/v2/crdt/sync` | read content |
| `POST` | `/api/v2/crdt/update` | update content |
| `POST` | `/api/v2/auth/logout` | read content |
| `GET` | `/api/v2/auth/session` | read content |
| `GET` / `POST` | `/api/v2/auth/tokens` | read / insert content |
| `DELETE` | `/api/v2/auth/tokens/{id}` | update content |
| `GET` / `PUT` | `/api/v2/workspace` | read / update content |
| `GET` / `POST` | `/api/v2/e2ee/devices` | read / update signed E2EE device records |
| `DELETE` | `/api/v2/e2ee/devices/{id}` | update content (signed device revocation) |
| `GET` | `/api/v2/e2ee/devices/{id}/revocation-impact` | read content (revocation impact diagnostic) |
| `GET` / `POST` | `/api/v2/e2ee/verifications` | read / update code-confirmed device verification challenges |
| `POST` | `/api/v2/e2ee/verifications/{id}/ack` | update content (target device acknowledgement) |
| `POST` | `/api/v2/e2ee/verifications/{id}/confirm` | update content (trusted initiator confirmation) |
| `GET` / `PUT` / `DELETE` | `/api/v2/e2ee/recovery` | read / update opaque recovery envelope |
| `GET` / `PUT` | `/api/v2/e2ee/mode` | read / update workspace E2EE mode (owner for PUT) |
| `GET` | `/api/v2/e2ee/catalog` | read incremental encrypted catalog delta |
| `GET` | `/api/v2/e2ee/catalog/snapshot` | consistent encrypted catalog snapshot with matching cursor (spec 0683) |
| `GET` | `/api/v2/e2ee/pages` | read encrypted page records |
| `GET` / `PUT` / `DELETE` | `/api/v2/e2ee/pages/{id}` | read / update encrypted page blob |
| `GET` / `POST` | `/api/v2/pages` | read / insert content |
| `GET` / `PATCH` / `DELETE` | `/api/v2/pages/{id}` | read / update content |
| `GET` | `/api/v2/pages/{id}/versions` | read content |
| `GET` | `/api/v2/blocks/{id}` | read content |
| `GET` / `PATCH` | `/api/v2/blocks/{id}/children` | read / update content |
| `PATCH` / `DELETE` | `/api/v2/blocks/{id}` | update content |
| `GET` | `/api/v2/search` | read content |
| `GET` / `POST` | `/api/v2/members` | read / insert content |
| `GET` / `PUT` | `/api/v2/shares` | read / update content |
| `GET` | `/api/v2/sync` | read content |
| `GET` | `/api/v2/export` | read content (owner-only) |
| `GET` / `POST` | `/api/v2/databases` | read / insert content |
| `GET` / `PATCH` / `DELETE` | `/api/v2/databases/{id}` | read / update content |
| `GET` / `POST` | `/api/v2/databases/{id}/data_sources` | read / insert content |
| `GET` / `PATCH` | `/api/v2/data_sources/{id}` | read / update content |
| `POST` | `/api/v2/data_sources/{id}/query` | read content |
| `GET` / `PATCH` | `/api/v2/pages/{id}/properties` | read / update content |
| `GET` | `/api/v2/pages/{id}/properties/{property_id}` | read content |
| `GET` / `POST` | `/api/v2/views` | read / insert content |
| `GET` / `PATCH` / `DELETE` | `/api/v2/views/{id}` | read / update content |
| `POST` | `/api/v2/views/{id}/query` | read content |
| `GET` / `POST` | `/api/v2/comments` | read / insert comments |
| `GET` / `PATCH` / `DELETE` | `/api/v2/comments/{id}` | read / insert comments |
| `PATCH` | `/api/v2/comments/{id}/state` | resolve/read/mute/reaction/edit state |
| `GET` | `/api/v2/users` | read content |
| `GET` | `/api/v2/users/{id}` | read content |
| `GET` / `POST` | `/api/v2/file_uploads` | read (owner-only) / insert content |
| `GET` | `/api/v2/file_uploads/{id}` | read content (owner-only) |
| `POST` | `/api/v2/file_uploads/{id}/send` | insert content |
| `POST` | `/api/v2/file_uploads/{id}/complete` | insert content |
| `GET` / `POST` | `/api/v2/webhooks` | read / insert content (owner-only) |
| `DELETE` | `/api/v2/webhooks/{id}` | update content (owner-only) |
| `POST` | `/api/v2/webhooks/{id}/verify` | insert content (owner-only) |
| `GET` | `/api/v2/webhook_deliveries` | read content (owner-only) |
| `GET` | `/api/v2/webhook_deliveries/dead_letters` | read content (owner-only) |
| `POST` | `/api/v2/webhook_deliveries/retry` | insert content (owner-only) |
| `POST` | `/api/v2/webhook_deliveries/requeue` | insert content (owner-only) |
| `GET` | `/api/v2/realtime` | read content |
| `POST` | `/api/v2/realtime/ticket` | read content (single-use socket ticket) |
| `GET` | `/api/v2/openapi.json` | read content (OpenAPI 3.1 document generated from the route policy table) |

Client SDKs and integration examples live in [`sdk/README.md`](../sdk/README.md)
(TypeScript, Python and n8n).

`GET /api/v2/openapi.json` returns the versioned OpenAPI 3.1 contract in the
standard data envelope. It is generated from the same policy table used for
capability, owner-only and page-scoped enforcement, so `tests/openapi.rs`
fails when a route method/path is added or removed without the published
contract changing. The document advertises Bearer authentication, the
`Ion-Of-Notes-Version` header, error/list envelopes and the checked-in DTO
surface schemas.

The capability column is the coarse route gate. In addition, every nested
resource (block, comment, database, data source, view) resolves its owning page
and requires read or write access to it. `GET /api/v2/workspace`,
`/api/v2/pages`, `/api/v2/search` and `/api/v2/sync` return principal-aware
projections. Workspace-level databases are owner-only. See
`docs/security/authorization.md`.

Moving a view to a data source or a database to a page requires write access to
the **destination** page. File uploads carry `created_by` and an optional
`page_id`: creating one for a page requires write access, and `send`/`complete`
require the creator (or the owner) plus page write access. `send` validates the
declared length, the 5 MB per-file attachment limit
(`media::MAX_ATTACHMENT_BYTES`) and the 1 GiB workspace quota, then
persists the raw bytes under the server uploads directory; `complete` requires
that stored body. Expired pending uploads and unreferenced files are pruned. See
`spec-138` and `spec-155`.

### 8.2 v2 list envelope (implemented)

List routes return:

```json
{
  "data": {
    "object": "list",
    "type": "page",
    "results": [],
    "has_more": false,
    "next_cursor": null
  },
  "error": null
}
```

- `page_size`: 1–100, default 100.
- `start_cursor`: omit on the first request; pass `next_cursor` back unchanged.
- Cursors are opaque and bound to the endpoint/query; malformed or mismatched
  cursors return `400 invalid_cursor`.
- `has_more`/`next_cursor` describe only the filtered, authorized result set
  for that query/sort, never the total workspace resource count; a page-list
  cursor cannot continue a different filter/query.
- `type` values: `page`, `search_result`, `member`, `share`, `change`,
  `page_version`.
- The client `*_page_v2` methods expose one page; `list_pages_v2` and the other
  unsuffixed helpers follow cursors with a termination guard.

### 8.3 v2 block model (implemented)

`BlockDto` carries `object`, `id`, `parent` (`page_id` or `block_id`),
`created_time`, `created_by`, `last_edited_time`, `last_edited_by`,
`in_trash`, `has_children`, `type` and type-specific payload fields
(`rich_text`, `checked`, `collapsed`, `table_width`, `cells`, …). Rich text
objects are `text`, `mention` or `equation` with `annotations`, `plain_text`
and `href`.

- `GET /api/v2/blocks/{id}` — retrieve one block.
- `GET /api/v2/blocks/{id}/children` — paginated direct children (a page id is
  accepted for top-level blocks).
- `PATCH /api/v2/blocks/{id}/children` — append children.
- `PATCH /api/v2/blocks/{id}` — update a block.
- `DELETE /api/v2/blocks/{id}` — move a block to trash (`in_trash: true`).
- Legacy `Block.text` is migrated to one rich text object; unsupported types
  are preserved as `type: "<original>"` with `unsupported_type`.

### 8.4 v2 properties and data sources (implemented)

- `Property` has `id`, `name`, `description`, `type` and type-specific
  `config` (select/status options, relation target, formula expression,
  rollup settings, unique-id prefix).
- `PageProperty` carries `id`, `type` and a typed `value`; `Page` stores them
  in `properties` keyed by property id.
- `Database` is a container of `data_sources`; `DataSource` owns the property
  schema and its `rows` (pages).
- `Workspace::ensure_data_sources` migrates legacy `TableRow` pages into a
  default database/data source with row pages and typed title/status/assignee/
  due values.
- Page property writes are `PATCH /api/v2/pages/{id}/properties`; omitted
  properties keep their values, arrays are replaced, and the documented clear
  rule is available through `PropertyValue::clear`.
- Property-item reads return a paginated `ListResponse<PageProperty>`.

### 8.5 v2 views (implemented)

- `View` has `id`, `parent`, `data_source_id`, `name`, `type`, `filter`,
  `sorts`, `configuration`, timestamps, users and `url`.
- Supported query layouts: table, board, calendar and list; gallery, timeline,
  form, chart, map and dashboard are represented but read-only/unsupported.
- `Filter` supports `and`/`or`, equals, not-equals, contains, empty,
  not-empty, greater/less-than and checkbox checks.
- `Sort` is `{ property, direction }` with ascending/descending.
- `POST /api/v2/views/{id}/query` filters/sorts the data-source rows, returns
  `ViewQueryResult { view_id, type, groups, pages, has_more, next_cursor }`,
  and groups board/calendar results. The filter/sort phase selects row
  indices; only the requested page is materialized.
- `ensure_views` creates one default table view per data source.

### 8.6 v2 comments, users and files (implemented)

- `CommentDto` carries `parent` (page or block), `discussion_id`,
  `property_id`, an optional `anchor { block_id, start, end }`, timestamps,
  `created_by`, rich text, attachments, an optional display name and
  `has_pending_attachments`.
- The anchor is a character range inside a block on the comment's page; the
  server validates block ownership, parent consistency and the range on create
  and update.
- Comments support page/block parents, up to three uploaded attachments and
  connection/user/custom display names. A comment may carry an attachment
  without text.
- `PATCH /api/v2/comments/{id}/state` carries only the changed state field;
  reactions toggle one emoji for the authenticated actor and never accept a
  client-supplied identity.
- `UserDto` distinguishes `person` and `bot`; profile fields are filtered by
  the connection's user-info capability. Bots expose owner, workspace id/name
  and `workspace_limits.max_file_upload_size_in_bytes`.
- `FileUpload` has a pending → uploaded lifecycle; `FileObject` is `file`,
  `file_upload` or `external`. Comments accept only uploaded file uploads.
- Local upload URLs are placeholders; a production object store is a future
  adapter behind the same contract.

### 8.7 v2 webhooks and event delivery (implemented)

- `WebhookSubscription` has `id`, `url`, `events`, `verification_token`,
  `status` (`pending`/`active`/`paused`/`deleted`) and `created_at`.
- The API list response uses `WebhookSubscriptionDto` and never serializes
  `verification_token`. The creation response uses `WebhookCreatedDto` and
  includes the secret once; webhook routes are owner-only.
- Creating a subscription stores it as `pending`; the endpoint becomes `active`
  only after `POST /api/v2/webhooks/{id}/verify` with the matching token.
- `WebhookEvent` carries `id`, `timestamp`, `workspace_id`, `subscription_id`,
  `integration_id`, `type`, `authors`, `accessible_by`, `entity`, `data` and
  `attempt_number`.
- Documented event types are supported for pages (`created`,
  `content_updated`, `properties_updated`, `moved`, `deleted`, `undeleted`,
  `locked`, `unlocked`, `transcription_block_transcript_deleted`), databases
  and data sources (`created`, `content_updated`, `schema_updated`, `moved`,
  `deleted`, `undeleted`), comments (`created`, `updated`, `deleted`), file
  uploads (`created`, `completed`, `expired`, `upload_failed`) and views
  (`created`, `updated`, `deleted`).
- Deliveries are signed with `X-Ion-Of-Notes-Signature: sha256=<hex>`, an
  HMAC-SHA256 over the raw JSON body keyed by the verification token.
- High-frequency page/database/data-source events are aggregated per
  subscription and entity in a persistent outbox. Comment, file-upload and view
  events are queued in the same outbox and delivered on the worker tick; no
  webhook network I/O runs while the workspace lock is held.
- The Axum adapter runs a background worker every
  `ION_OF_NOTES_WEBHOOK_INTERVAL_SECS` seconds (default 30). The worker moves
  the outbox into delivery records under the lock, sends outside it, then
  applies the results under the lock again.
- Failed deliveries are retried with exponential backoff up to 8 attempts; the
  delivery log records the last status, error, attempt count, next attempt time
  and `dead_lettered`.
- `GET /api/v2/webhook_deliveries` lists the log,
  `GET /api/v2/webhook_deliveries/dead_letters` lists exhausted deliveries,
  `POST /api/v2/webhook_deliveries/retry` schedules an immediate retry on the
  next worker tick and `POST /api/v2/webhook_deliveries/requeue` resets one
  dead-lettered delivery (`{"id":"delivery-..."}`).
  **Known limitation.** In the cluster harness, a failed snapshot write
  could still produce HTTP 200 on manual retry. Check the durable schedule
  before relying on it. See [R12-03](review-response.md#twelfth-review).
- Subscription URLs must be HTTPS; loopback HTTP is accepted only when the
  server enables the explicit development override.
- Delivery uses the `WebhookSender` port. The default `UreqWebhookSender` uses
  ureq + rustls, a 5-second timeout and no automatic redirects; non-2xx
  statuses are recorded in the delivery log. Tests inject a recording sender.

### 8.8 v2 limits and operations (implemented)

- `Plan` is `free`, `business` or `enterprise`; it configures limits only, not
  billing. `RequestBudget { plan, members, blocks }` derives the policy.
- Per-connection budgets are 180 requests/minute on Free and 600 on Business/
  Enterprise. The shared workspace budget scales from that value. Both use a
  fixed 60-second window.
- The default limiter is in-process. `--database` also wires a SQLite
  `rate_limits` store, so server instances sharing one database share the
  workspace budget; `SqliteRateLimiter` implements the same decision shape.
- A rejected request returns `429 rate_limited` with
  `additional_data.rate_limit_reason` (`public_api_request_rate_limit` or
  `public_api_space_request_rate_limit`) and `additional_data.retry_after`.
- `529 service_overload` is returned while the server reports overload and
  carries the same `retry_after` guidance.
- Request-size checks run before any mutation: 500 KB body, 1000 block
  elements, 2000-character rich text/URL, 1000-character equation, 100 items
  per rich-text/multi-select/relation/people array, 200-character email/phone.
  Violations return `400 validation_error` with `additional_data.limit`.
- `GET /api/v2/workspace/confirmation?since=<revision>` returns workspace
  metadata, page order, changed page payloads and a collaboration cursor for
  incremental save confirmation. It sets `reset_required` when a full
  workspace snapshot is needed (synthetic/structural changes, deletions,
  stale cursor or truncated change history).
- A Free workspace with more than one member has a 1000 lifetime-block limit.
  The write that reaches the limit succeeds; the next block-creating request
  returns `403 restricted_resource` with `additional_data.block_limit:
  "block_creation"`. Reads, deletes and non-creating edits keep working.
- `If-Match: <workspace-version>` enables optimistic concurrency: a stale value
  returns `409 conflict_error` with `additional_data.current_version`.
- A write that was saved but could not build its response returns
  `503 service_unavailable` with `additional_data.retry_guidance`,
  `retry_after` and, for creates, `committed_resource_id`. Clients read the
  object instead of repeating the write.
- `Retry-After` is emitted as an HTTP header from
  `additional_data.retry_after`, so header and body agree.
- Client `RetryPolicy` retries `429`/`529`, retries `500`/`502`/`503`/`504`
  only for idempotent methods, honours `Retry-After`, uses capped exponential
  backoff with caller-supplied jitter, and never retries
  `public_api_request_blocked` or a plan-limit `403`.

```mermaid
flowchart LR
    V1[Current /api v1] --> KEEP[Keep stable]
    V1 --> V2[/api/v2 implemented/]
    V2 --> F[030 versioning + errors + capabilities]
    V2 --> P[031 pagination]
    V2 --> B[032 rich text + blocks]
    B --> D[033 properties + data sources]
    D --> W[034 views]
    V2 --> C[035 comments + users + files]
    V2 --> H[036 webhooks]
    V2 --> L[037 limits]
```

The v2 contract is **not** a claim of Notion wire compatibility. We use our
own header name and route prefix; the public API informs the shape, not our
identity. The detailed acceptance criteria and test scenarios are in
`spec/spec-030` … `spec/spec-037`.

## 9. Compatibility strategy

1. Keep the DTOs in `src/collab.rs` or `crates/ion-model/src/*`, the routes in `src/server/routes/*` and the use cases in `src/server/handlers/*`.
2. Add production adapters behind `WorkspaceApi`, `WorkspaceStore` and
   `CollabStore`; do not rewrite the domain.
3. Derive the external contract only from public behavior (B4); record every
   entry with an evidence level.
4. When a public source confirms or contradicts a decision, update ADR-003 and
   this file **before** changing code.
5. Contract tests (`tests/contract.rs`) will drive the real `Client` against a
   mock built from the derived contract (B5).

## 10. Examples

Create a page:

```http
POST /api/pages
Content-Type: application/json

{"title":"Roadmap","icon":"R","parent":null}
```

```json
{
  "data": {
    "id": "8c1e5b2a-0000-4000-8000-000000000000",
    "title": "Roadmap",
    "icon": "R",
    "parent": null,
    "favorite": false,
    "blocks": [],
    "rows": [],
    "updated_at": "2026-11-08 12:00"
  },
  "error": null
}
```

Read a page that does not exist:

```json
{ "data": null, "error": "page not found" }
```

Sync after cursor 4:

```json
{
  "data": {
    "cursor": 6,
    "changes": [
      {"seq": 5, "page_id": "p-home", "op": "Update", "actor": "m-owner"},
      {"seq": 6, "page_id": "p-home", "op": "Update", "actor": "m-owner"}
    ]
  },
  "error": null
}
```


## Awareness deltas (spec-371)

The first awareness update for a newly joined session sends a full `awareness` snapshot. Later cursor/selection updates send `awareness_delta { updated, removed }`; rapid updates can coalesce per session to the latest cursor and leave emits a delta removal. The server filters updated entries by page access per connection and the desktop client merges deltas into its remote awareness map.

## Native server administration

The Axum server serves the minimal administrative portal at `/` and `/admin`; `/app` redirects to `/admin`, and the browser document editor is retired (specs 0664–0667).

`GET /admin` is enabled in native tray mode. It serves a local operations
page linking to the administrative portal/account, health, readiness and metrics. The
page is limited to loopback clients. Restart and shutdown are native tray
commands rather than HTTP endpoints.

Legacy page, search, export and import requests reject encrypted mode. Same-workspace replacements cannot change mode (spec 617). Incremental encrypted catalog polling uses the cursor delta endpoint (spec 0660); private/shared page writes share one revisioned snapshot path (spec 0653).

### Device delivery (spec 629)

The final verification POST accepts an optional `key_envelope`. The desktop
signs the confirmation payload extended with a newline, `device-envelope:v1`,
another newline and the compact serialized HPKE envelope in model field order.
Both the envelope and trust transition commit together. Legacy confirmations
without an envelope retain the original signature input and do not deliver a key.
Upgrade both desktops and restart old pending comparisons before pairing.


## MLS page sharing

Legacy recovery operations on `/api/v2/e2ee/recovery` require the workspace
owner. MLS recipients establish device trust through the existing
code-confirmation flow. Their signed confirmation can omit a legacy
workspace-key envelope.

- `GET /api/v2/e2ee/mls/pages` lists managed ciphertext snapshots, explicit
  grants and ordered MLS deliveries for the authenticated member's groups.
- `GET /api/v2/e2ee/mls/key-packages` lists available public packages from
  active, trusted devices.
- `POST /api/v2/e2ee/mls/mutations` accepts a device-signed request with an
  operation ID and returns an object with an optional `page` field. A device
  can publish its own KeyPackage. A full-access group device can advance
  grants and the epoch. Removal names a device leaf. Rotation with an
  unchanged roster carries an OpenMLS self-update commit. An edit or
  full-access group device can save a
  snapshot at the current revision and epoch. Permission errors return
  `403`. Conflicting revisions, stale rosters or unavailable packages
  return `409`.

An initial transition can migrate an existing snapshot by replacing its
workspace-derived ciphertext at the expected revision. Legacy page and sync
writes cannot update managed snapshots. Pages with legacy encrypted attachments
or an active legacy sync log require a separate content migration before MLS
conversion.
