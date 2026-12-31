# Spec 0733: Acknowledge mutations after typed response decoding

## Purpose and scope

Close R24-03: the typed client dropped a pending mutation identity from the
HTTP status before decoding the typed response body. A 201 response with an
empty, incomplete or incompatible body was treated as complete, so the next
retry created a second resource. Pending intent completion now happens only
after the typed response is decoded successfully; 2xx decode failures remain
uncertain and keep the original identity.

## Evidence used

- R24-03 reproduction: HTTP 201 with an incomplete body followed by retry
  produced two comments with different idempotency keys.
- Spec 0728 typed committed-without-response client outcomes.

## Acceptance criteria

- **Given** a mutation returns 2xx with a valid typed envelope, **then** the
  client returns the typed value and completes the pending intent.
- **Given** a mutation returns 2xx with an empty, incomplete or incompatible
  body, **then** the client returns a decode/error result and keeps the
  original idempotency key for the next retry.
- **Given** a mutation returns a definitive 4xx validation/conflict error,
  **then** the pending identity is completed; 410, 429 and 5xx remain pending.
- **Given** a retry after a 2xx decode failure, **then** the server replays the
  committed resource without creating a duplicate.

## Test scenarios

- `tests/client.rs`:
  `typed_client_retains_pending_identity_when_success_body_cannot_be_decoded`
- Existing client and remote idempotency suites.

## Plan and task list

1. Add the red corrupt-201 comment retry regression.
2. Decode the typed envelope before removing the pending identity; complete it
   only on a valid typed value or a definitive non-2xx rejection.
3. Run client tests; update docs/changelog/index.

## Verification

- Red: the retry created two comments with distinct keys.
- Green: client suite passes (19 tests); the retry replays the original comment.
