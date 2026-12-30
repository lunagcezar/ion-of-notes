# Spec 0728: Typed committed-without-response client outcomes and durable results

## Purpose and scope

Close R23-05: HTTP 410 `mutation_response_unavailable` was surfaced as a
generic API error and lost structured commit information; typed clients also
generated a new idempotency key on user retry, duplicating committed comments.
Add a typed `CommittedWithoutResponse` client outcome, retain pending mutation
identities across retries, prepare durable typed responses for comment, block,
upload, page and MLS mutations, and reconcile comment creation against the
committed comment when an outcome has no stored response.

## Evidence used

- R23-05 reproduction: receipt failure, 410 replay, then new typed-client
  submission created two comments.
- Specs 0718/0720 typed page replay and durable mutation retention.

## Acceptance criteria

- **Given** a v2 410 with `mutation_response_unavailable`, **then**
  `v2_response_error` returns `ClientError::CommittedWithoutResponse` with
  mutation/revision metadata.
- **Given** a typed client mutation returns 503, **then** retrying the same
  method/path/body reuses the original `Idempotency-Key`; successful or
  rejected requests release the pending identity.
- **Given** receipt storage fails after a comment/block/upload/page/MLS
  mutation commits, **then** the durable outcome contains the typed response
  and replay returns the original response shape.
- **Given** a legacy outcome without a response for comment creation, **then**
  the typed client reconciles by listing comments and returns the existing
  matching comment without submitting a second comment.

## Test scenarios

- `tests/remote.rs`:
  - `typed_client_reuses_pending_comment_identity_after_receipt_failure`
  - `typed_client_reconciles_committed_comment_without_response`
- Existing keyed replay/restart tests.

## Plan and task list

1. Add the pending-identity map and typed 410 error in `ion-client`.
2. Prepare typed responses before writes for comments, blocks, uploads, pages,
   media and MLS.
3. Reconcile committed comment creation on 410 in the client extension.
4. Add typed retry/legacy-410 regressions and run suites.

## Verification

- Both typed comment regressions pass with exactly one persisted comment;
  prepared typed responses replay without duplicate mutations.
