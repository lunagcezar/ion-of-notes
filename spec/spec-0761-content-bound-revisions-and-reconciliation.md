# Spec 0761: Content-bound workspace revisions and confirmation reconciliation

## Purpose and scope

Close R29-01. Workspace versions alone did not prove that the client held the
content at that revision. `Workspace` now carries a deterministic
`revision_digest` bound to its content and version, every version bump refreshes
it, and same-workspace full replacements require both the current revision and
digest. A stale copy that merely copies the numeric version is rejected instead
of overwriting a confirmed peer edit. Remote confirmations reconcile the
authoritative server snapshot with local pending edits through one model
function, preserving both peer changes and the user's draft.

## Evidence used

- R29-01 reproduction: local PATCH, concurrent peer PATCH on another page,
  copying only the current version number, then a full replacement erased the
  peer edit after SQLite reopen.
- `src/ui/remote_worker.rs`, `src/ui/apply/remote.rs`,
  `src/ui/apply.rs`, `src/server/usecases/workspace.rs`.

## Acceptance criteria

- **Given** a workspace write, **then** `revision_digest` changes with its
  content and version and is persisted by JSON, SQLite and PostgreSQL adapters.
- **Given** a same-workspace replacement with the current numeric version but
  content from an older base, **then** V1/V2 replacement and snapshot submission
  reject it without changing pages or revisions.
- **Given** an accepted replacement using the current revision and digest,
  **then** the replacement persists and survives restart.
- **Given** a remote page/CRDT confirmation, **then** revision and digest only
  advance when the local base matches; otherwise the authoritative snapshot is
  reconciled preserving peer pages and local pending changes.
- **Given** a failed confirmation fetch, **then** the editor does not advance
  its revision/digest blindly.

## Test scenarios

- `tests/persistence.rs`:
  `workspace_replacement_requires_matching_content_revision`
- `tests/persistence.rs`:
  `confirmation_reconciliation_preserves_peer_and_local_changes`
- `tests/failure_matrix.rs`:
  `concurrent_peer_edit_survives_stale_replacement_and_restart`,
  `confirmation_reconciliation_keeps_peer_page_creation_and_local_duplicate`
- Existing workspace replacement and CRDT tests.

## Plan and task list

1. Add content digest to `Workspace` and sync it on every version bump and
   store roundtrip.
2. Validate content base on replacement/snapshot submission.
3. Reconcile remote confirmations with a pure workspace merge and propagate
   revision/digest only for matching bases.
4. Run persistence/remote/CRDT tests and update docs/changelog/index.

## Verification

- Green: the new content-revision and reconciliation tests pass; core suite
  passes with digest persistence through SQLite.
