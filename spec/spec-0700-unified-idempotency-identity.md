# Spec 0700: Unified idempotency identity across adapters

## Purpose and scope

Close R21-04: the in-memory idempotency cache keyed entries by member, operation
id and request fingerprint, so the same operation id with a different payload
created a second entry instead of conflicting. Use one operation identity
(`workspace + member + operation id`) for memory and durable adapters, keep the
fingerprint as a stored attribute, and return HTTP 409 when an existing
operation id is reused with another request.

## Evidence used

- R21-04 reproduction: creating page A with key X returned 201 and creating
  page B with key X returned 201 instead of 409.
- Spec 0697 durable mutation outcome and receipt storage.

## Acceptance criteria

- **Given** an in-memory server, **when** the same `Idempotency-Key` is reused
  with a different payload, **then** the second request returns 409 and no
  second page is created.
- **Given** a SQLite-backed server across restart, **then** the same key with
  a different payload also returns 409 and durable state is unchanged.
- **Given** an existing operation id with the same payload, **then** the stored
  response/outcome is replayed without executing the mutation again.

## Test scenarios

- `tests/remote.rs`:
  - `idempotency_key_reused_with_different_payload_conflicts_in_memory`
  - `idempotency_key_reused_with_different_payload_conflicts_after_restart`

## Plan and task list

1. Add the red in-memory mismatch test and durable restart mismatch test.
2. Remove the fingerprint from the in-memory cache key and compare the stored
   fingerprint on replay.
3. Run the idempotency and remote suites; update docs, changelog and index.

## Verification

- Red: in-memory mismatch returned 201 and created the second page.
- Green: both memory and SQLite mismatch tests return 409 without a second
  page; matching-key replay tests remain green.
