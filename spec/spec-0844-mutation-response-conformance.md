# Spec 0844: Conformance between mutation response, GET, replay, restart and backup

## Purpose and scope

Close R33-04 verification requirement. Add a durable SQLite conformance test
covering create, no-op/content PATCH, move, duplicate and workspace replace:
response equals subsequent GET, SQLite reopen preserves the same normalized
DTOs, keyed create replay returns the same normalized page, and backup/restore
preserves final workspace.

## Evidence used

- R33 recommendation to assert `mutation_response == subsequent_get` and
  preserve DTOs across replay/restart.
- Existing idempotency and snapshot persistence contracts.

## Acceptance criteria

- **Given** each page mutation response, **then** immediate GET returns the
  same page/workspace with normalized revision.
- **Given** SQLite restart, **then** persisted pages equal mutation responses.
- **Given** keyed create replay, **then** same normalized page is returned.
- **Given** backup and restore, **then** restored workspace equals final
  confirmed workspace.

## Test scenarios

- `tests/workspace_sequences.rs::page_mutation_responses_match_get_replay_restart_and_backup`

## Plan and task list

1. Add durable mutation conformance test across response/GET/replay/restart/
   backup.
2. Verify with SQLite and fix any response mismatch.
3. Commit.

## Verification

- Durable conformance test passed: create/no-op/edit/move/duplicate/replace
  responses matched GET; reopened SQLite matched DTOs; keyed create replay
  matched GET; backup/restore matched final workspace.
