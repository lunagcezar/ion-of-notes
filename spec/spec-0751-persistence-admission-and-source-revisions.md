# Spec 0751: Centralized persistence admission, source revisions and bounded recovery

## Purpose and scope

Close R27-01, R27-02 and R27-03. Every ordinary persistence path now checks
one central admission gate so full snapshots, collaboration writes and desktop
snapshots cannot run while recovery is unknown/failed. Desktop snapshots carry
and validate their source workspace/revision, rejecting stale drafts instead
of overwriting recovered pages. Recovery timeout paths no longer perform
synchronous diagnostic reads that could block past the deadline.

## Evidence used

- R27-01: `persist()`, `persist_collab()` and desktop snapshot writes during
  `OutcomeUnknown` removed a durably committed page.
- R27-02: stale desktop snapshot after recovery overwrote recovered revision;
  current-revision control preserved it.
- R27-03: blocked diagnostic store read kept recovery request alive past its
  timeout.
- Specs 0731, 0741, 0748, 0749 and 0750 recovery and client work.

## Acceptance criteria

- **Given** persistence health is not `Healthy`, **then** `persist()`,
  `persist_collab()`, scheduled writes, collaboration candidates, snapshot
  queueing and desktop snapshot submission return `WouldBlock`/fail closed
  without changing durable data.
- **Given** a delayed keyed write commits while health is `OutcomeUnknown`,
  **then** blocked full writes preserve the durable page and a retry recovers
  the page and matching receipt.
- **Given** a desktop snapshot built from an older workspace revision, **then**
  submission fails without removing recovered pages; a snapshot built from the
  current revision succeeds, flushes and survives restart.
- **Given** workspace id differs, **then** snapshot submission fails.
- **Given** the worker barrier times out, **then** no blocking workspace or
  collaboration read is performed; recovery returns `OutcomeUnknown` within
  the configured barrier deadline and later retry recovers.
- **Given** an explicit `WorkspaceSnapshotSubmission`, **then** its
  `workspace_id`, `expected_revision`, `operation_id` and `workspace` are
  accepted for the documented contract.

## Test scenarios

- `tests/persistence.rs`:
  `outcome_unknown_blocks_direct_full_writes_and_keeps_durable_page`
- `tests/persistence.rs`:
  `blocked_diagnostic_reads_do_not_extend_recovery_timeout`
- `tests/persistence.rs` (desktop feature):
  `desktop_snapshot_requires_current_revision_after_recovery`
- Existing R26 delayed-commit/recovery and app snapshot tests.

## Plan and task list

1. Add central ordinary-write admission and apply it to all direct write paths.
2. Add `WorkspaceSnapshotSubmission` with source revision validation and wire
   the desktop snapshot API through it.
3. Remove synchronous diagnostic reads from barrier timeout; rely solely on
   the bounded worker barrier.
4. Run persistence/app tests; update docs/changelog/index.

## Verification

- Green: persistence suite passes; full writes blocked during unknown outcome,
  stale desktop snapshots rejected, recovered page preserved through updated
  snapshot/full persistence/restart and blocked diagnostic reads return 503
  within the deadline.
