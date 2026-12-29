# Spec 411 — Real-sized media upload limits and binary request pipeline

## Purpose and evidence

Resolve R7-03. Video validation allows 50 MiB but uploads fail above 2 MiB
(local store) or roughly 500 KiB (HTTP JSON body validation) because binary
uploads pass through JSON size checks and lossy string conversion.

## Acceptance criteria

- Binary upload routes (`/api/v2/media/video`, `/api/v2/media`, file upload send) bypass JSON `validate_request` body limits and preserve raw bytes without lossy UTF-8 conversion.
- Route-level body limits match documented feature limits: video up to 50 MiB, image 5 MB, comment/file attachments their documented limits; Axum body cap permits the largest allowed upload.
- One shared source of truth defines video size limits used by UI validation and server enforcement; per-file upload store limit accepts videos up to the video limit.
- Boundary integration tests cover just-under/just-over limits for both local and HTTP transports, including a multi-megabyte remote video round-trip.

## Test scenarios (written before implementation)

- `tests/media.rs` — local boundary video/image/file upload sizes.
- `tests/web.rs` / `tests/remote.rs` — HTTP multi-megabyte video upload, download and limit rejection.
- `tests/ui.rs` or media validation tests — shared limit consistency.

## Design

Detect binary routes in the v2 pipeline/HTTP adapter, skip JSON limit validation and lossy body conversion for them, configure Axum route-level limits, and raise the default upload store limit to match the largest media policy while keeping image/attachment policy explicit.

## Plan

- [ ] Separate binary upload pipeline from JSON body limits.
- [ ] Align limits and route-level Axum body caps.
- [ ] Add boundary and multi-megabyte local/HTTP tests.

## Verification

- Green, `cargo test --locked --test media --test remote --test web --test limits`.
- Video uploads up to 50 MiB (shared `media::MAX_VIDEO_BYTES`), images up to
  5 MB, attachments up to 5 MB; binary routes skip JSON validation and lossy
  string conversion with route-specific transport limits.
- Tested boundary rejection above image limit and multi-megabyte local/HTTP
  video round-trips.
