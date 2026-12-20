# Spec 440 - Bound binary upload buffering before authentication

## Purpose and evidence

Resolve R9-04. The Axum fallback reads up to 50 MiB with `to_bytes` before
authentication or rate limiting, copies the bytes into `Vec<u8>` and video
validation copies them again. Unauthenticated requests can amplify memory
before receiving 401.

## Acceptance criteria

- Binary upload routes authenticate and enforce runtime/rate budgets before
  reading/buffering the request body; unauthenticated or rate-limited requests
  are rejected without consuming payload bytes.
- The authenticated binary path avoids redundant full-buffer copies and
  validates video/media from borrowed bytes while preserving the shared media
  limits and existing error contract.
- Tests prove an unauthenticated oversized/slow upload is rejected before the
  body is polled and that authenticated uploads still round-trip.

## Test scenarios

- `tests/web.rs`: unauthenticated binary upload with a body stream that must
  not be polled returns 401; rate-limited upload rejects before body read;
  authenticated video/image upload still succeeds.
- `tests/media.rs` / `tests/limits.rs`: shared borrowed validation and limits.

## Plan

- [x] Add pre-body authentication/rate-limit preflight for binary uploads.
- [x] Remove redundant body/media copies on the upload path.
- [x] Add buffering and regression tests.

## Verification

- Green, `cargo test --locked --no-default-features --test web --test media --test limits`.
- Axum binary uploads run version/auth/runtime/rate/capability/authorization preflight before `to_bytes`; preflight charges the rate budget once and the full dispatch reuses that charge. Video validation now returns borrowed metadata and stores the request bytes directly instead of duplicating the buffer; `validate_video` stays as a compatibility wrapper.
