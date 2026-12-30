# Spec 0688: Encrypted editor accessibility projection

## Purpose and scope

Close R20-12. The TalkBack tree was built from `workspace.page(current_page)`
even in E2EE workspaces, while the encrypted editor renders a separate
decrypted projection. TalkBack therefore saw different pages, blocks, status
and editability than the visible editor.

## Evidence used

- R20-12 inspection: `src/ui/accessibility.rs` built main content from
  `self.workspace.page`, while `self.e2ee.editor` owns the decrypted pages.
- Existing encrypted editor UI tests in `tests/ui.rs`.

## Acceptance criteria

- **Given** an E2EE workspace, **when** TalkBack reads the main region, **then**
  it exposes the encrypted editor projection: locked/unlocked state, encrypted
  page list, selected title, blocks/values, read-only access state, conflict
  actions, issues, recovery actions and encrypted save status.
- **Given** a dirty E2EE draft, **then** the status node reports unsaved
  encrypted changes and the Save encrypted page action is available; **when**
  saved, **then** status reports all encrypted changes saved.
- **Given** an editable encrypted title or block, **then** TalkBack can focus
  it and `SetValue` updates the E2EE draft through the editor projection.
- **Given** a locked or read-only encrypted page, **then** title/blocks are
  read-only/disabled and actions are rejected.

## Test scenarios

- `tests/accessibility.rs`:
  - `accessibility_represents_encrypted_editor_projection_and_actions`
  - existing accessibility tests remain green.
- `tests/i18n.rs`: locale keys for encrypted accessibility status/actions.

## Verification

- `cargo test --test accessibility`
- `cargo test --no-default-features --test i18n`
