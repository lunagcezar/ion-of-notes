# Spec 0778: Recover rejected desktop snapshots on the same instance

## Purpose and scope

Close R30-03. A desktop snapshot queued asynchronously records its durable
mutation-outcome context and baseline revisions. If its worker transaction
fails, the instance detects the failure latch before another full persist or a
retry, reloads the durable baseline, clears the failed worker state and then
allows a correct same-instance retry. A later unrestricted `persist()` cannot
resurrect the rejected in-memory snapshot without its outcome.

## Evidence used

- R30-03 A: retry on the same instance after async SQLite failure saw
  in-memory revision 1 while disk stayed revision 0.
- R30-03 B: later `persist()` wrote the rejected workspace without its durable
  operation outcome.

## Acceptance criteria

- **Given** an async snapshot write fails, **then** the in-memory candidate is
  not treated as a confirmed baseline and `persist()`/`persist_collab()` fail
  closed while the rejected snapshot is unrecovered.
- **Given** the failure condition clears and the same snapshot submission is
  retried on the same instance, **then** the server restores the durable
  baseline first, accepts the retry at revision 0, flushes revision 1 and
  persists the effect/outcome once.
- **Given** a successful snapshot confirmation, **then** stale pending recovery
  context is cleared and durable replay still works.

## Test scenarios

- `tests/persistence.rs`:
  `rejected_snapshot_recovers_on_same_instance_before_retry_or_full_write`
- Existing `snapshot_submission_persists_effect_and_outcome_atomically` and
  snapshot operation-id tests.

## Plan and task list

1. Register baseline/pending recovery context for snapshot submissions and
   detect the worker failure latch in snapshot retry and full write admission.
2. Reload durable baseline before retrying and clear stale recovery context.
3. Add same-instance retry/persist regression and run persistence suite.

## Verification

- Green: both same-instance scenarios pass; later `persist()` fails without
  writing the rejected snapshot, retry applies exactly once and survives
  SQLite reopen.
