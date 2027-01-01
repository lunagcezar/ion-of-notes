# Spec 0755: Propagate authoritative workspace revisions after incremental desktop edits

## Purpose and scope

Close R28-01. Ordinary desktop edits are persisted with incremental page
`PATCH` requests, which advance the server workspace revision without returning
the whole workspace. The editor now reads the authoritative in-process server
revision after an incremental commit and advances both its active and committed
source revision. A following structural snapshot is then validated against the
real content base instead of being rejected as stale revision 0. The revision
is only advanced after the server accepted the incremental write; stale
snapshot content is never promoted by copying the latest revision.

## Evidence used

- R28-01: block edit (incremental `PATCH`) followed by workspace rename or
  page structure change failed with `stale workspace snapshot: expected
  revision 0 but server is at 1`.
- `src/ui/apply.rs::commit_edits` and `submit_editor_snapshot`.
- Existing `tests/persistence.rs::desktop_snapshot_requires_current_revision_after_recovery`.

## Acceptance criteria

- **Given** the desktop editor commits an incremental page edit, **then** the
  active workspace and committed baseline learn the authoritative local server
  revision after the write succeeds.
- **Given** a subsequent structural edit (create, duplicate/delete, reorder or
  workspace setting change) needs a snapshot, **then** the snapshot is accepted
  and persists with the previously edited page content.
- **Given** an incremental write fails or only partly succeeds, **then** only
  the committed pages and the server's unchanged/advanced revision are recorded;
  uncommitted local edits remain pending for retry.
- **Given** a server revision advances from recovery without a local
  incremental commit, **then** a stale desktop snapshot is still rejected.

## Test scenarios

- `tests/ui.rs`:
  `incremental_edit_propagates_revision_for_following_structural_save`
- Existing `tests/persistence.rs` stale/current desktop snapshot regressions.

## Plan and task list

1. Add the red headless UI regression: edit the page title, wait for the
   incremental save confirmation, duplicate the page via shortcut and require
   the structural snapshot to reach the persistent workspace file.
2. Read the authoritative local server revision after `execute_plan_report`
   in `commit_edits` and update the active/committed workspace versions.
3. Run UI and persistence snapshot tests; update docs/changelog/index.

## Verification

- Green: the red UI regression failed before the change and now persists the
  duplicate page after the incremental edit; existing stale/current snapshot
  tests remain green.
