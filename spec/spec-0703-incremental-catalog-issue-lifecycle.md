# Spec 0703: Incremental MLS catalog issue lifecycle

## Purpose and scope

Close R21-09: incremental encrypted catalog updates appended repeated issues
for the same page and left previously loaded entries with no stale/recovery
state. Replace issues by page id, model per-entry catalog state
(`Current`, `Stale`, `RecoveryRequired`, `Conflict`, `Removed`), keep local
drafts, and disable editing/announce stale content until the page recovers.

## Evidence used

- R21-09 static inspection of `src/ui/e2ee/editor.rs` incremental catalog
  handling.
- Specs 0688/0689 encrypted editor accessibility and incremental MLS updates.

## Acceptance criteria

- **Given** two incremental catalog deltas that report the same page issue,
  **then** the editor retains one issue entry for that page instead of
  accumulating duplicates.
- **Given** a previously loaded page that appears in an issue without a
  successful replacement, **then** the entry is marked stale/recovery-required,
  displays that it is the last available version, and is not editable.
- **Given** a page later succeeds or is removed, **then** its issue is cleared
  or replaced consistently and local drafts remain preserved.
- **Given** TalkBack/accessibility projection, **then** stale entries report
  non-editable state and the issue list remains de-duplicated.

## Test scenarios

- `tests/remote.rs`:
  `encrypted_editor_incremental_catalog_replaces_repeated_issue`
- Existing encrypted editor accessibility/refresh tests.

## Plan and task list

1. Add `EntryState` to encrypted editor entries and apply it in rendering and
   accessibility editability checks.
2. Replace issues by page id during catalog delta merges; map issues onto
   existing entries and clear issues when pages load/removed.
3. Add the repeated-delta issue regression test and localized stale banner.
4. Run remote/accessibility/E2EE tests; update docs, changelog and index.

## Verification

- `encrypted_editor_incremental_catalog_replaces_repeated_issue` passed with
  one issue label after two repeated deltas.
- `cargo test --test e2ee_sharing` and `cargo test --test accessibility` passed.
