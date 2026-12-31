# Spec 0735: Complete a reconciled client intent

## Purpose and scope

Close R24-05: after a 410 committed-without-response outcome was reconciled,
the client kept the original idempotency key pending forever. A later explicit
identical submission was treated as a retry and returned the old resource.
Successful reconciliation now completes the original pending intent so the
next submission creates a new operation with a fresh identity.

## Evidence used

- R24-05 reproduction: after successful comment reconciliation, a second
  intentional identical submission returned the first comment id and left the
  comment count at one.
- Specs 0733 and 0734 decode-before-acknowledgement and resource-bound
  recovery.

## Acceptance criteria

- **Given** a pending comment creation is recovered through its explicit 410
  resource identity, **then** the client completes the pending intent after
  returning the recovered comment.
- **Given** the user submits the same content again after reconciliation,
  **then** the client allocates a new idempotency key and the server creates a
  distinct second comment.
- **Given** an ambiguous legacy outcome that cannot be reconciled, **then** the
  pending intent remains uncertain and is not silently completed.

## Test scenarios

- `tests/remote.rs`:
  `reconciled_comment_completes_its_intent_before_a_new_identical_submission`
- `committed_comment_recovery_uses_the_recorded_resource_identity`

## Plan and task list

1. Add the red reconciled-intent then identical-submission regression.
2. Expose explicit pending-intent completion and call it after successful
   resource reconciliation.
3. Run remote comment tests; update docs/changelog/index.

## Verification

- Green: reconciled comment is returned, a subsequent identical submission
  creates a second distinct comment and both comments are listed.
