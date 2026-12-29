# spec-167 - Library context menu and rename

- Status: implemented (2026-11-30)
- Related: `spec-024`, `spec-165`, `spec-166`

## Purpose and scope

Right-clicking a Library row opens the Notion-style page menu: favorite,
edit icon, rename, open in new tab, open in side peek, copy link, move to a
page, move to trash and a last-editor footer. Rename uses a small dialog so a
page can be renamed without leaving Library.

## Acceptance criteria

A1. **Given** a Library row, **when** it is right-clicked, **then** the menu
shows Add/Remove Favorites, Edit icon, Rename, Open in new tab, Open in side
peek, Copy link, Move to (submenu), Move to Trash and a "Last edited" footer.

A2. **Given** the favorite action, **then** it toggles `page.favorite` through
the same `SidebarCmd::ToggleFavorite` path as the sidebar.

A3. **Given** Edit icon, **then** the page opens and the icon picker appears.

A4. **Given** Rename, **then** a dialog with the current title, Cancel and Save
appears; Enter/Save commits a non-empty trim, Escape/Cancel closes without
changing the page.

A5. **Given** Open in new tab, **then** the page opens in a new tab and Library
closes. Open in side peek keeps Library open with that page in the side pane.

A6. **Given** Move to, **then** the submenu lists every page except the page
itself and its descendants; choosing one moves the page, and the old/new
subpage markers are repaired. A cycle is refused.

A7. **Given** Move to Trash, **then** the page and descendants move to the
trash through `spec-165`.

A8. **Given** the footer, **then** the last editor (`page.created_by`) and the
formatted `page.updated_at` are shown.

## Test scenarios

- `tests/model.rs`: `moving_a_page_repairs_markers_and_rejects_cycles`.
- `tests/ui.rs`: `library_context_menu_exposes_the_notion_actions_and_last_editor`.
- Screenshot: `ION_OF_NOTES_SHOW=rename`.
- Manual: right-click a row in a running window and exercise each action.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- Library rows call `Response::context_menu`; every action becomes an existing
  `Command` (`ToggleFavorite`, `SelectPage` + `OpenIconPicker`, `ActivateNewTab`,
  `OpenPeek`, `CopyPageLink`, `MovePage`, `DeletePage`).
- `Workspace::move_page` owns cycle checks, parent assignment and marker
  repair, so the menu stays a presentation adapter.
- `Command::BeginRenamePage` / `SetPageRenameInput` / `CommitPageRename` /
  `CancelPageRename` hold a `(page_id, draft_title)` pair in the app and view
  snapshot. The dialog renders from that snapshot.
- The last-editor footer uses the existing page metadata; no new persistence
  field is introduced.

## Plan / tasks

- [x] Add the failing model/UI tests and this spec.
- [x] Add `Workspace::move_page` with cycle and marker repair.
- [x] Add `MovePage` and rename commands/state/dialog.
- [x] Add the context menu with all actions and footer.
- [x] Update docs, counts and screenshots.
