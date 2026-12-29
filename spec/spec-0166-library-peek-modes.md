# spec-166 - Library peek modes

- Status: implemented (2026-11-30)
- Related: `spec-024`, `spec-165`

## Purpose and scope

Selecting a page in Library should open it beside the list instead of replacing
the list. The side panel is the default **side peek**; a **Switch peek mode**
menu offers **center peek**, **full page** and **new tab**. Closing the peek
returns the mode to side peek.

## Acceptance criteria

A1. **Given** the Library, **when** a page row is clicked, **then** it opens in
a right side peek panel and the list stays visible.

A2. **Given** an open side peek, **when** "Switch peek mode" chooses Center,
**then** the same page is shown in a centered floating panel over Library.

A3. **Given** an open peek, **when** Full page is chosen, **then** the page
opens in the current tab, Library closes and the peek is cleared.

A4. **Given** an open peek, **when** New tab is chosen, **then** the page opens
in a new tab and the peek is cleared.

A5. **Given** any peek mode, **when** the peek is closed (X, close Library or a
full-page/new-tab transition), **then** the stored mode returns to
`PeekMode::Side`.

A6. **Given** a peek page, **then** its header/body is the same `render_page`
used by the main content, with copy-link and favorite actions in the peek bar.

A7. **Given** a double-clicked Library row, **then** the page opens as a normal
full page (the existing behavior remains reachable).

## Test scenarios

- `tests/ui.rs`: `peek_modes_default_to_side_and_expose_every_label`.
- Screenshots: `ION_OF_NOTES_SHOW=library-peek` and `library-center`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `PeekMode` lives in `ui::commands` with `Side` as the serde-free default and
  a label for the menu.
- `IonOfNotesApp` stores `peek_page: Option<String>` and `peek_mode: PeekMode`;
  `ViewState` clones the snapshot so the peek can render another page without
  changing the current page.
- `Command::OpenPeek` opens the side panel, `ClosePeek` clears it and resets
  the mode, and `SetPeekMode` switches presentation.
- Library splits the content with `ui.allocate_ui_with_layout`: the list gets
  the remaining width, the peek gets a clamped 42% pane (360-620 px). Center
  peek uses a non-resizable `egui::Window` anchored at the center.
- The peek reuses `render_page` through a `pub(in crate::ui::render)` export;
  the page width subtracts the peek gutter so text wraps inside the pane.
- The row click opens a peek; double-click keeps the full-page path.
- Closing Library or opening another overlay clears the peek and mode.

## Plan / tasks

- [x] Add the failing mode test and this spec.
- [x] Add `PeekMode`, app/view state and commands.
- [x] Split Library into table + side pane and add center peek.
- [x] Add copy-link/favorite and the mode menu.
- [x] Reset the mode on close/full-page/new-tab.
- [x] Update docs, counts and screenshots.
