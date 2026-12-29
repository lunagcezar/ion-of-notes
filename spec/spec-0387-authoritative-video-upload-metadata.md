# Spec 387 — Authoritative video upload metadata

## Purpose and evidence

Resolve sixth-review finding R6-06. The server records the real creator,
timestamps, size, status and page after uploading a video. The desktop
currently reconstructs a second record using its own time and an empty creator.

## Acceptance criteria

- Given an accepted video upload, when the server returns success, then the
  response carries the persisted `FileUpload` alongside the existing receipt.
- Given a successful upload, when the desktop reconciles its current session,
  then both the visible projection and its committed baseline use the exact
  record returned by the server.
- Given an older server that returns only the receipt, when the upload is
  acknowledged, then the client retrieves the record by ID. A failure to read
  metadata reports partial success without retrying the upload or fabricating
  a record.

## Test scenarios

- Compare the authenticated upload response with the server's persisted
  record, including ownership and timestamps.
- Exercise the receipt-only response with a typed metadata lookup and verify
  failed lookup remains distinct from failed upload.

## Plan

- [x] Observe the absent server record and missing typed fallback.
- [x] Return and reconcile the canonical upload through the existing worker.
- [x] Verify the API contract and update the changelog.

## Verification

- Red, `cargo test --locked --no-default-features --test media` — the response
  omitted the `file_upload` present in server state.
- Red, `cargo test --locked --no-default-features --test client receipt_only_video_upload_resolves_the_record_without_repeating_the_upload`
  — the client did not expose a metadata lookup for a receipt-only response.
- Green, `cargo test --locked --test client --test media --test remote --test web --test i18n`
  — 66 passed. The server response matched the stored record, and the legacy
  receipt test observed one upload and one lookup on both success and failure.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 477 core
  tests, 187 desktop tests and Markdown validation passed.
