# spec-165 - Subpage lists, trash and sidebar page creation

- Status: implemented (2026-11-30)
- Related: `spec-024`, `spec-057`, `spec-064`

## Purpose and scope

Documents need to show their child pages as a subpage list after the body, and
deleting a page must move it (and its descendants) to the trash instead of
erasing it. The sidebar's redundant "New page" row is removed; page creation
stays in Library and in the page actions menu.

The subpage list is represented by consecutive `ChildPage` marker blocks. Each
marker stores the child page id in `block.text`. Existing child pages are
normalized into markers on load, so seed data and old workspaces get the list
without a migration command.

## Acceptance criteria

A1. **Given** a page with child pages, **when** it renders, **then** the
document shows one row per child page after the body, with the page icon and
title.

A2. **Given** a subpage row, **when** it is clicked, **then** the child page
opens. A hovered row exposes a delete control that moves the child page to the
trash.

A3. **Given** the last block is a `ChildPage` marker run, **when** the page
renders, **then** an "Add a page" row follows the run and creates a child page
through `NewPage(Some(parent))`.

A4. **Given** a normal block after a subpage run, **when** a later subpage is
created, **then** its marker starts a new run after that block instead of
joining the earlier list.

A5. **Given** a page with descendants, **when** it is moved to trash, **then**
the page and every descendant have `trashed = true`, their data remains, and
all subpage markers pointing at them are removed.

A6. **Given** a trashed page, **when** it is restored, **then** the page and its
descendants are active again.

A7. **Given** the Library, **when** the Trash tab is selected, **then** only
trashed pages are listed; normal, Favorites, Shared, Private and Archive views
exclude trashed pages.

A8. **Given** the sidebar, **when** it renders, **then** it no longer offers a
"New page" row. Library's New page button and the page actions "Add a page"
item remain.

## Test scenarios

- `tests/model.rs`: `subpage_blocks_follow_the_last_subpage_run`,
  `subpage_lists_normalize_once_for_existing_children`,
  `trashing_a_page_marks_its_descendants_and_cleans_subpage_lists`.
- `tests/server.rs`: `creating_a_subpage_adds_a_marker_to_the_parent_document`.
- `tests/ui.rs`: `library_trash_shows_only_trashed_pages`.
- Screenshot: `ION_OF_NOTES_SHOW=subpages` on the Projects page.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `Page::append_subpage` pushes a `BlockKind::ChildPage` marker. Consecutive
  markers form one run; a normal block ends the run.
- `Workspace::normalize_subpage_lists` adds markers for existing children
  idempotently. It runs from `normalize_legacy_icons` and the seed builder.
- `Page::plain_text` skips child-page markers so page ids never enter search
  or summaries.
- `Workspace::trash_page` / `restore_page` operate on `subtree_ids` and clean
  markers. `Page.trashed` is serde-defaulted, so JSON and SQLite page blobs
  migrate in place.
- `Command::DeletePage` now trashes instead of calling the destructive client
  delete. `Command::RestorePage` restores.
- `render_page` renders marker runs with `render_subpage_row` and
  `render_add_subpage_row`; the height index measures the rows like any block.
- Deleting a marker block (single or selection) trashes its child page.
- The sidebar `New page` row is gone; `Add subpage` is in the page actions
  menu and the subpage list footer.

## Plan / tasks

- [x] Add the failing model/server/UI tests and this spec.
- [x] Add `Page.trashed`, subpage markers, normalization, trash/restore.
- [x] Render subpage rows and the add-page footer.
- [x] Switch DeletePage to trash and add RestorePage.
- [x] Remove the sidebar New page row and add Add subpage to page actions.
- [x] Update docs, counts and screenshots.
