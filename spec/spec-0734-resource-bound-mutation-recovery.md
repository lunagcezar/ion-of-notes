# Spec 0734: Resource-bound committed mutation recovery

## Purpose and scope

Close R24-04: recovering a committed comment from a legacy 410 outcome used
heuristic matching by parent, text and attachment presence. With two identical
comments, recovery could return a different operation's comment. Committed
mutation outcomes now persist an explicit resource identity, 410 errors expose
it, and the typed client recovers comments by that identity. Legacy outcomes
without resource metadata are reported as ambiguous instead of guessed.

## Evidence used

- R24-04 reproduction: recovering comment A returned newer identical comment B.
- Specs 0697, 0718, 0728 and 0733 committed outcome/receipt persistence and
  typed client recovery.

## Acceptance criteria

- **Given** a keyed comment creation commits, **then** its outcome records
  `resource_kind = "comment"`, the exact `resource_id` and committed revision.
- **Given** the original response is unavailable but the resource identity is
  present, **then** 410 additional data carries the resource fields and the
  typed client fetches and returns that exact comment.
- **Given** another identical comment exists, **when** the first operation is
  recovered, **then** the first comment is returned and no comment is created.
- **Given** a legacy outcome with no resource identity, **then** the client
  reports `CommittedWithoutResponse` and does not guess another comment.

## Test scenarios

- `tests/remote.rs`:
  `committed_comment_recovery_uses_the_recorded_resource_identity`
- Existing `typed_client_reconciles_committed_comment_without_response`.

## Plan and task list

1. Add the red identical-comment recovery regression and legacy ambiguity check.
2. Add `CommittedMutationResource` to the shared mutation outcome contract and
   record comment creation resources before the durable write.
3. Expose resource fields in 410 additional data and recover comments by id in
   the typed client; remove heuristic comment matching.
4. Run remote/comment tests; update docs/changelog/index.

## Verification

- Red: the outcome had no resource identity and the old heuristic returned the
  newer comment.
- Green: both comment recovery tests pass; exact original id is returned and
  legacy outcomes remain ambiguous without duplication.
