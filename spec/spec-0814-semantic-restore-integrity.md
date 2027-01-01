# Spec 0814: Semantic integrity validation after workspace restore

## Purpose and scope

Close R31 §11.2. Workspace bundle restore now runs read-only semantic
verification on the staged restored database and uploads before publication.
It recomputes and compares the workspace revision digest when present, checks
unique page IDs, parent existence/cycle/tree consistency (including active
children under active parents), `ChildPage` marker targets, completed upload
bodies and comment attachment upload references. Corrupted-but-manifest-valid
bundles are rejected with IntegrityMismatch at Verification phase and nothing
is published to the destination.

## Evidence used

- R31 Restic/restore recommendation: backup can faithfully reproduce a
  database whose contents are already inconsistent with its digest/order/tree/
  markers/attachment references; restore drills need semantic checks.
- `src/ops/workspace_bundle.rs`, `src/store/sqlite.rs` read-only snapshot load.

## Acceptance criteria

- **Given** restored workspace content differs from its stored revision digest,
  **then** restore fails with `IntegrityMismatch` before publishing.
- **Given** duplicate/missing-parent/trashed-parent pages or invalid
  `ChildPage` marker targets, **then** restore rejects the bundle.
- **Given** completed upload metadata missing its body or comment attachment
  referencing missing upload/body, **then** restore rejects the bundle.
- **Given** a valid bundle, **then** restore still succeeds and existing
  recovered-server tests open and use restored content.
- **Given** old/empty digest, **then** digest comparison applies when present
  rather than rejecting legacy snapshots unnecessarily.

## Test scenarios

- `tests/release.rs::restore_rejects_semantically_inconsistent_workspace_bundle`
- Existing `workspace_bundle_recovers_media_accounts_and_history`, release
  bundle tests and Restic restore drill.

## Plan and task list

1. Add read-only snapshot workspace/collab loader (no staged migrations).
2. Add semantic verification before bundle publication.
3. Add corrupted-digest restore regression and run release/ops tests.
4. Update persistence-integrity docs and commit.

## Verification

- Red/green: corrupted-digest bundle fails restore with IntegrityMismatch and
  no destination; all 12 release/ops tests pass including valid bundle restore.
