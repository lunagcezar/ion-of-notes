# Spec 0736: Binary-aware mutation identity and upload retry

## Purpose and scope

Close R24-06: typed clients computed pending mutation identities before binary
upload bodies were attached. Two different videos sent to the same endpoint
therefore reused one idempotency key; after a lost first response the second
upload was rejected with 409. Request construction now includes raw body bytes
before deriving the pending identity, and a shared binary request builder is
used by video and file-upload sends.

## Evidence used

- R24-06 reproduction: video A committed with key K, its response was lost,
  video B reused K and the server returned 409.
- Specs 0728, 0733 and 0734 typed client identity and recovery behavior.

## Acceptance criteria

- **Given** two binary uploads with different bytes to the same path/page,
  **then** each pending request receives a distinct idempotency key.
- **Given** the first upload committed but its response was lost, **when** a
  different file is uploaded next, **then** it commits with a new key instead
  of conflicting with the first.
- **Given** the same binary request is retried after an uncertain response,
  **then** it reuses the same key.
- **Given** the pending fingerprint, **then** method, URL, raw binary or text
  payload and bearer/session context are all covered.

## Test scenarios

- `tests/client.rs`:
  `binary_uploads_with_different_content_use_distinct_pending_identities`
- Existing client/comment/media suites.

## Plan and task list

1. Add the red lost-response video A then video B regression.
2. Build complete binary requests before assigning pending identities and use
   a SHA-256 digest of method, path, payload bytes and authorization context as
   the pending key.
3. Run client tests; update docs/changelog/index.

## Verification

- Red: second upload reused the first key and returned 409.
- Green: second distinct video upload returns 201 and both uploads are stored.
