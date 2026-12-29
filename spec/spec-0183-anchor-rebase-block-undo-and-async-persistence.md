# spec-183 - Anchor rebasing, block undo and background local persistence

- Status: implemented (2026-12-01)
- Related: `spec-131`, `spec-141`, `spec-146`, `spec-182`

## Purpose and scope

The comment audit left three items deliberately deferred: comment anchors did
not follow text edits before the range, undo cloned the whole page for a text
edit, and the local transport still performed the debounced store write on the
egui thread. This spec closes all three with shared model operations and one
background persistence worker.

## Acceptance criteria

A1. **Given** an anchored comment, **when** text is inserted or deleted before
   its range, **then** both offsets move by the same character delta.

A2. **Given** an anchored comment, **when** text is inserted inside the range,
   **then** the end moves and the start stays. An insertion exactly at the end
   stays outside the range; an insertion exactly at the start is part of it.

A3. **Given** an anchored comment, **when** a deletion covers the range,
   **then** the range collapses to the deletion point instead of drifting or
   panicking.

A4. **Given** a replacement inside the range, **then** the range moves onto the
   inserted text and keeps a valid `start <= end`.

A5. **Given** a page update, a v2 block text update or a CRDT update, **then**
   the server rebases its anchored comments from the old and new block text.

A6. **Given** a local text edit, **then** the client rebases its own comments
   immediately and keeps them synchronized with the server through the normal
   page/CRDT path without a full-workspace replace.

A7. **Given** a focused block edit, **when** the undo interval elapses, **then**
   the undo entry stores that block only; undo/redo restores its text without
   reverting another block changed in the same frame.

A8. **Given** a title, structural or multi-block command, **then** the existing
   page or workspace snapshot is still used.

A9. **Given** the local desktop transport, **when** the debounce commits a
   page, **then** the JSON/SQLite write runs on one background worker and the
   UI call returns without store I/O.

A10. **Given** a full write queue or no worker, **then** the commit falls back
    to the synchronous store write so no edit is dropped.

A11. **Given** a shutdown or test flush, **then** queued writes drain before the
    durable file is read.

A12. **Given** a background write failure, **then** the failure is counted and
    exposed in `/metrics` and logs.

## Test scenarios

- `tests/model.rs`: `text_edits_rebase_comment_anchors_in_every_direction`.
- `tests/comments.rs`: `page_and_block_text_edits_rebase_comment_anchors_on_the_server`.
- `tests/ui.rs`: `block_undo_patch_restores_only_the_edited_block`.
- `tests/ui_crdt.rs`: `tracked_edit_reports_the_character_delta_for_anchor_rebasing`.
- `tests/persistence.rs`: `background_persistence_flushes_a_page_commit_off_the_caller_thread`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `model::TextEdit::between` derives one character replacement from the
  previous and next text, with append/backspace fast paths.
- `model::rebase_comment_anchor` maps every range with a half-open interval
  rule; `rebase_comments_for_block` and `rebase_comments_between_pages` are the
  two entry points used by the client and server.
- `CrdtSession::track_text` computes and remembers the edit for both transports;
  `apply_text_edit` applies the already computed edit to Yrs only when a remote
  target needs it.
- `UndoCapture::Block` / `UndoEntry::Block` clone one block. The block editor
  publishes its focused block id in egui temp data; the next frame captures
  that block instead of the page.
- `WorkspaceServer::enable_async_persistence` moves `Arc` store handles into one
  worker with a bounded channel. `commit_write` schedules a page/block/snapshot
  job; full queues fall back to the synchronous path. `flush_persistence` is a
  barrier job; `persist()` flushes before its synchronous durability check.

## Plan / tasks

- [x] Add `TextEdit` and the anchor mapping rules.
- [x] Rebase on client text edits, undo/redo, remote projection and CRDT sync.
- [x] Rebase on server page, block and CRDT updates.
- [x] Capture a focused-block undo patch instead of the whole page.
- [x] Add the background local persistence worker, flush and failure metric.
- [x] Update tests, changelog and docs.
