# Spec 0684: Unified page editability policy across inputs

## Purpose and scope

Close R20-05. TalkBack's accessibility tree built block actions from the
current page without consulting the page lock/trash state, so `SetValue` could
edit a locked page while the visual editor refused it. Centralize the policy on
`Page::editable()` and apply it to rendering, commands and accessibility.

## Evidence used

- R20-05 reproduction: locked workspace page accepted accessibility `SetValue`
  and changed block text in memory.
- Existing visual guards in `render/content/page.rs` and `apply/blocks.rs`.

## Acceptance criteria

- **Given** a locked, trashed or archived page, **then** `Page::editable()` is
  false and title/blocks are read-only across mouse, keyboard and TalkBack.
- **Given** a locked page in the accessibility tree, **then** block nodes have
  no Click/SetValue actions, are marked read-only/disabled, and title/blocks
  are announced as read-only.
- **Given** TalkBack attempts to click/focus/set a block, toggle a to-do, rename
  the title or append a block on a non-editable page, **then** the action is
  rejected and content is unchanged.
- **Given** content commands from any path, **then** block lookup and CRDT text
  application only touch editable pages.

## Test scenarios

- `tests/accessibility.rs`:
  - `accessibility_rejects_edits_on_locked_pages_and_announces_read_only`
  - existing accessibility action/tree tests remain green.
- Existing UI/block integration suites remain green.

## Verification

- `cargo test --test accessibility`
- `cargo test --test ui`
