# Spec 0756: Revision-guarded workspace replacements and snapshot operation identity

## Purpose and scope

Close R28-02 and R28-03. Ordinary `PUT /api/workspace` and
`PUT /api/v2/workspace` replacements now validate that a same-workspace
snapshot was built from the current workspace revision, so a stale snapshot
cannot remove recovered pages. Explicit `WorkspaceSnapshotSubmission` values
require coherent `expected_revision` and `workspace.version` fields, reject
empty operation ids and use the operation id plus a content fingerprint for
durable replay/conflict handling. Remote incremental saves also propagate the
authoritative server revision so a subsequent structural replacement is not
rejected as stale.

## Evidence used

- R28-02: V1/V2 `PUT /api/workspace` called `replace_workspace` without a
  source revision check; a stale snapshot overwrote current content. The
  remote worker still submitted full replacements after incremental edits.
- R28-03: snapshot submission validated `expected_revision` but accepted a
  contradictory `workspace.version`; `operation_id` was not used for
  deduplication or content validation.
- `src/server/usecases/workspace.rs`, `src/ui/remote_worker.rs`,
  `src/ui/apply/remote.rs`, `src/server/crdt.rs`.

## Acceptance criteria

- **Given** a replacement snapshot for the same workspace id whose version is
  not the current server revision, **then** V1 and V2 `PUT /workspace` reject
  it with validation failure and leave workspace state and revision unchanged.
- **Given** a replacement built from the current revision, **then** it is
  accepted, bumps the revision once and persists the snapshot.
- **Given** a catalog transition to a different workspace id, **then** the
  explicit workspace switch remains supported.
- **Given** a snapshot submission whose `expected_revision` differs from
  `workspace.version`, **then** it is rejected without mutation.
- **Given** the same non-empty `operation_id` replay with the same content,
  **then** submission returns the current workspace without another write;
  reuse with different content or an empty id is rejected.
- **Given** remote page `PATCH` or CRDT update success, **then** the editor
  learns the authoritative workspace revision returned by the server so a
  following structural snapshot uses the real base revision.

## Test scenarios

- `tests/persistence.rs`:
  `workspace_replacements_require_the_current_source_revision`
- `tests/persistence.rs` (desktop feature):
  `snapshot_submission_validates_coherence_and_operation_identity`
- Existing desktop stale/current snapshot, app workspace transition and
  clustered replacement regressions.

## Plan and task list

1. Add red regressions for stale V1/V2 replacements and incoherent/reused
   snapshot submissions.
2. Validate same-workspace source revisions in `replace_workspace`; validate
   snapshot coherence and deduplicate/conflict-check `operation_id` through
   durable idempotent receipts.
3. Return the bumped revision in CRDT update outcomes and propagate remote
   page/CRDT save revisions into the editor baseline.
4. Run persistence/app/cluster/remote tests; update docs/changelog/index.

## Verification

- Green: stale replacements rejected on both V1 and V2 while current
  replacements succeed; snapshot replay does not bump the revision and
  conflicting id reuse is rejected; existing cluster replacement, app
  transition and snapshot tests pass.
