# spec-182 - Comment persistence, frame cost and shared surfaces

- Status: implemented (2026-12-01)
- Related: `spec-131`, `spec-136`, `spec-141`, `spec-171`, `spec-176`,
  `spec-177`, `spec-180`, `spec-181`

## Purpose and scope

The Kimi and ChatGPT audits of v4 found that resolve/read/mute/reaction/edit
changed only the local workspace, that remote comment writes ran on the UI
thread, that the comment projection was rebuilt four times per frame with
quadratic grouping, that the highlighted-range layout was `O(text × marks)`,
and that several visual containers, buttons and avatars were duplicated. This
spec fixes the functional persistence path first, then the comment and picker
frame cost, then the shared presentation primitives.

## Findings addressed

| Finding | Resolution |
| --- | --- |
| v2 resolve/read/mute/reaction/edit were local-only | `CommentStateInput` + `PATCH /api/v2/comments/{id}/state`; every UI action persists |
| Comment writes blocked the remote UI thread | `RemoteWorker` creates, updates and deletes comments and uploads attachments off-thread, with optimistic rows |
| Workspace diff ignored `workspace.comments` | `PageDiff::comments_changed` requires the full replace only as a fallback; the comment API is the normal path |
| Author identity used a display name | comments use `CommentDisplayName::User`; reactions use the authenticated member id, never `"Local user"` |
| Composer allowed attachment-only but the handler rejected it | both page and inline handlers accept text **or** attachment |
| Four comment projections per frame | one cached `PageCommentProjection` per page/data revision |
| `inline_threads`/`ordered_comments` were linear/quadratic | one workspace pass, discussion index, parent map and per-thread sets |
| `append_comment_ranges` was `O(text × marks)` | interval sweep with a no-marks fast path |
| Excerpt copied the whole block twice | byte/char single pass limited to 80 characters |
| Block lookup repeated through the workspace | one recursive page block index |
| Sidebar flattened the tree every frame | `SidebarCache` keyed by tree + expanded revision |
| Picker filters rescanned and re-localized the catalog | cached emoji rows and icon indices keyed by query/locale/assets |
| Duplicate containers, headers, avatars, CTAs and labels | `surface_frame`, `panel_header`, `avatar`, `primary_button`, `secondary_button`, `picker_cell`; duplicate `section_label` and the reaction wrapper removed |
| Comment layout numbers were hardcoded | `COMMENT_*` and `DISCUSSION_*` semantic constants |
| Local mode ran CRDT work with no remote target | `remote.is_remote()` is checked before `local_text` |
| Command application cloned large text commands | commands are moved out of the queue with `mem::replace` |

## Acceptance criteria

A1. **Given** a v2 comment, **when** the user resolves, marks read, mutes,
reacts or edits it, **then** the change reaches the server and survives a
reload.

A2. **Given** a remote connection, **when** a comment or attachment is sent,
**then** the comment row appears immediately with a pending id and the UI
thread never performs the upload/request.

A3. **Given** a failed remote comment write, **then** the optimistic state is
restored (or the pending row removed) and a status message explains the error.

A4. **Given** two members reacting to the same comment, **then** each identity
keeps at most one reaction and the chip count reflects both; changing the
reaction replaces it and choosing the same emoji removes it.

A5. **Given** a comment with an attachment but no text, **then** sending is
accepted by the frontend and the server.

A6. **Given** a page with anchored comments, **then** threads, counts, marks and
page rows are produced by one projection and an unchanged frame reuses it.

A7. **Given** a page with many comments, **then** grouping and ordering are
near `O(C log C)` and do not scan the comment list per root.

A8. **Given** a block with no comment marks, **then** layout appends one run
without building a character buffer; with marks, the run is split by one
interval sweep.

A9. **Given** nested blocks, **then** their comments receive the tree order and
every touched nested block is counted and highlighted.

A10. **Given** a frame that only scrolls, **then** the sidebar rows and picker
filter results are reused instead of rebuilt.

A11. **Given** the local transport, **then** a text edit does not build a Yrs
update or encode it.

A12. **Given** comment surfaces, **then** headers, avatars, CTAs and container
frames come from `widgets` and layout numbers from `constants`.

## Test scenarios

- `tests/comments.rs`: `comment_state_updates_persist_resolve_read_mute_reaction_and_edit`
- `tests/comments.rs`: `comment_state_update_rejects_an_empty_body`
- `tests/comments.rs`: `a_comment_accepts_an_attachment_without_text`
- `tests/model.rs`: `diff_detects_a_comment_state_change_outside_the_page_tree`
- `tests/ui.rs`: `comment_projection_caches_and_indexes_nested_blocks`
- `tests/ui.rs`: `comment_projection_orders_nested_block_threads_in_tree_order`
- `tests/ui.rs`: `a_comment_spanning_blocks_counts_once_on_each_block`
- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon`
- `tests/ui.rs`: `picker_avatar_template_and_toolbar_metrics_are_shared`
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `model::CommentStateInput` is a separate write shape from `CommentInput`.
  The server resolves the actor for reactions; the client never supplies one.
- `ui::comments::PageCommentProjection` owns threads, `threads_by_block`,
  counts, marks and page rows. `CommentCache` keys it by page, comment
  fingerprint and current member id; text edits and structure commands call
  `invalidate`.
- `apply::comments` owns the optimistic write path. `last_committed.comments`
  follows every comment mutation so the debounced workspace diff cannot send a
  duplicate comment while the worker is in flight.
- `RemoteWorker` reads the attachment on its own thread, checks its size from
  metadata before reading, uploads the bytes with the binary request body and
  only then creates the comment.
- `append_comment_ranges` sorts start/end events once and emits segments from
  byte offsets; the empty-marks path appends the original text directly.
- `widgets` owns the semantic surface, header, avatar, picker cell and button
  recipes; `surface_frame` uses the dialog or popover token.

## Deferred, documented boundaries

- Anchor rebasing after text edits before the range remains outside the
  initial inline-comment scope (`spec-131`); the projection now has the block
  index needed to add it later. **Resolved in `spec-183`.**
- Local persistence still commits in-process after the debounce window. The
  local transport has no network round trip, and moving the in-process JSON
  adapter to another thread would require a second server handle; the remote
  path is the one that must not block and now does not. **Resolved in
  `spec-183` with a background store worker.**
- Undo keeps a page patch per typing burst. A per-block patch would reduce the
  copy further but is independent of the comment findings. **Resolved in
  `spec-183` for focused block edits.**

## Plan / tasks

- [x] Add the comment state contract, use case, route and client method.
- [x] Persist every comment state action from the UI.
- [x] Route remote create/update/delete/upload through the worker with
      optimistic rows and rollback.
- [x] Fix author and reaction identity.
- [x] Accept attachment-only comments.
- [x] Replace four projections with one cached projection.
- [x] Index discussion grouping and reply ordering.
- [x] Sweep comment ranges and excerpt without whole-text copies.
- [x] Cache sidebar rows and picker filters.
- [x] Share surfaces, headers, avatars, CTAs, picker cells and constants.
- [x] Extract the comment surfaces from `render/content/page.rs` into
      `page_comments.rs` so the page entry point no longer grows per comment
      feature.
- [x] Update tests, `CHANGELOG.md`, requirements, data model, API contract,
      UI guidelines and review response.
