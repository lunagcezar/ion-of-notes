# Spec 0762: Atomic desktop snapshot effect and durable operation outcome

## Purpose and scope

Close R29-02. Desktop snapshot submission now participates in the existing
durable mutation-outcome transaction instead of writing a separate idempotent
response receipt. The workspace, collaboration state, revisions and operation
outcome commit or roll back together through `SnapshotStore::persist_with_outcome`;
async confirmation still happens through the persistence worker. A receipt can
no longer outlive a missing effect, and a committed effect can no longer lose
its replay identity.

## Evidence used

- R29-02 A: page write failure still left an idempotent receipt, replaying
  success while durable state remained initial.
- R29-02 B: receipt insertion failure persisted the workspace but lost the
  operation identity, making replay fail as stale.
- `src/server/usecases/workspace.rs`, `src/server/persistence.rs`.

## Acceptance criteria

- **Given** a desktop `WorkspaceSnapshotSubmission`, **then** its operation
  outcome is attached to the same persistence job/transaction as the snapshot.
- **Given** a failed snapshot write, **then** no receipt/outcome is durable and
  retry after clearing the failure applies the snapshot exactly once.
- **Given** a failed outcome insert, **then** the workspace write rolls back and
  retry applies the snapshot exactly once.
- **Given** a successful SQLite transaction, **then** restart replay of the
  same `operation_id` returns the accepted workspace without a revision bump.
- **Given** no transactional store, **then** a bounded in-memory outcome still
  deduplicates same-process replay.

## Test scenarios

- `tests/persistence.rs`:
  `snapshot_submission_persists_effect_and_outcome_atomically`
- `tests/persistence.rs`:
  `snapshot_submission_validates_coherence_and_operation_identity`
- Existing async keyed mutation atomicity tests.

## Plan and task list

1. Wrap snapshot install/commit in `with_cluster_mutation` using the operation
   identity and fingerprint.
2. Look up replay through committed mutation outcomes instead of separate
   idempotent response rows.
3. Retain an in-memory outcome only for non-transactional local stores.
4. Add SQLite trigger regressions for both failure directions; update docs.

## Verification

- Green: both failure directions leave durable state unchanged and retry
  persists/relays the workspace once after restart.
