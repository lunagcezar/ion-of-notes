# spec-174 - Inline comment send from the floating toolbar

- Status: implemented (2026-11-30)
- Related: `spec-136`, `spec-171`, `spec-173`

## Purpose and scope

The Comment panel opened from the floating selection toolbar accepted text but
Send appeared to do nothing: no counter, no thread and no text marker, and the
input kept its text. This spec makes the send deterministic, keeps failures
visible and confirms that inline comments survive a CRDT sync.

## Acceptance criteria

A1. **Given** a text selection with the comment panel open, **then** Send
re-publishes the panel's exact block and character range in the same command
batch before adding the comment, even if a page click cleared the stored
inline selection.

A2. **Given** a successful send, **then** the comment is created once, its
block counter and thread appear on the next frame, the marked characters show
the yellow underline, and the comment input is cleared.

A3. **Given** a failed send (empty text or an API error), **then** the panel
stays open and shows the status instead of closing silently, so the text is
preserved and the reason is visible.

A4. **Given** a page synchronized through CRDT, **then** creating an inline
comment keeps its anchor ranges and the block counter/marker projections.

A5. **Given** the send came from the block counter popup, **then** the same
composer card is used and the popup stays available for further comments.

## Test scenarios

- `tests/ui.rs`: `the_comment_panel_republishes_its_target_before_sending`.
- `tests/ui.rs`: `inline_comments_survive_a_crdt_sync`.
- `tests/ui.rs`: `a_comment_spanning_blocks_counts_once_on_each_block`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `render_comment_panel` receives the resolved `Target` and, on Send, pushes
  `SetInlineSelection` for that target followed by `AddInlineComment`.
- The toolbar no longer pushes `CloseBlockToolbarPanel` with the send; the
  `AddInlineComment` success branch closes the panel and clears the input, so
  an early return or API error leaves the panel and its status visible.
- The status is also rendered inside the shared composer card used by the block
  popup.
- Comments live in `Workspace.comments`, outside the CRDT page projection;
  `project_crdt_page` only replaces page blocks and data sources, so anchors
  and counters survive sync. The new test locks that behaviour in.

## Plan / tasks

- [x] Re-publish the target immediately before the send command.
- [x] Close the panel and clear the input only on success.
- [x] Show send status in the shared composer.
- [x] Add the CRDT survival regression test.
- [x] Update docs, counts and changelog.
