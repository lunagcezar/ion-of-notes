# Spec 352 - Video playback, viewer integration and transcoding decision

After spec 351 stores validated videos, decide and implement how videos are
played in the desktop viewer and in the browser `/app`, including whether
transcoding is offered, with an explicit ADR before coding so the project does
not accidentally pull in a heavy media stack.

## Purpose and scope

- Record an ADR comparing playback/transcoding options: opening in the OS
  default handler, desktop embedded player dependency, browser `<video>` using
  an authenticated range endpoint, and optional external transcoder (e.g.
  FFmpeg) versus no transcoding.
- Implement the chosen path:
  - a safe authenticated streaming/download endpoint with Range support and
    correct MIME/Content-Disposition for browser playback;
  - a desktop viewer action for a stored video (embedded playback if chosen,
    otherwise explicit open-in-system-player with clear UI; never execute or
    render arbitrary bytes inline);
  - if transcoding is chosen, a bounded background pipeline that turns
    accepted inputs into the standard MP4 target outside the workspace lock,
    with concurrency/time/size limits, temp-file cleanup and failure reporting.
- Out of scope: live streaming, camera capture, timeline editing, audio-only
  files, DRM, platform-specific hardware codecs unless the ADR selects one.

## Evidence

- `src/ui/image_asset.rs`/image viewer handle images only; the viewer frame
  was left as a future video extension point in spec 346.
- Spec 351 defines accepted video kinds, metadata and blob storage.
- The desktop uses eframe/egui with no media framework dependency today; the
  project's dependency and RustSec policy favors avoiding large native stacks
  unless justified.
- `docs/operations/deployment.md` notes the browser `/app` is intentionally minimal and
  same-origin; the browser has native `<video>` support when served with the
  right headers.

## Acceptance criteria

- Given the project before this spec's implementation, there is an accepted ADR
  in `docs/adr-*.md` naming the playback and transcoding choice, rejected
  alternatives and dependency/security impact; no playback code depends on an
  undecided stack.
- Given a stored video owned/readable by the signed-in user, when they request
  its stream/download URL, then the server checks session/page authorization,
  serves only that stored blob with the validated MIME, supports `Range`
  requests for seeking/size, and rejects traversal/unknown id with no byte
  disclosure.
- Given a user opens a video from the desktop viewer, when playback is
  requested, then the UI either plays it through the chosen embedded path or
  opens the validated stored file with the OS handler, reports errors in the
  UI, and never passes an arbitrary user path or unvalidated MIME to the OS.
- Given a stored video is removed or access is revoked, when the old URL is
  requested, then it no longer serves bytes.
- Given transcoding is enabled by the ADR, when a valid input is submitted, then
  it runs in a bounded worker (queue/concurrency limits), applies the standard
  MP4 target, preserves the original if it fails or is cancelled, cleans temp
  files, enforces resource/time caps and reports progress/error; if transcoding
  is rejected by the ADR, the UI/API clearly documents accepted formats and
  returns an actionable error instead of attempting conversion.
- Given the browser `/app` plays a video, when the stream is served, then range
  responses, content type and CSP/media headers work without exposing another
  origin or requiring inline scripts.

## Test scenarios (written before implementation)

1. ADR review test/documentation check: ADR referenced from the spec and
   `docs/index.md`; dependency/audit impact recorded.
2. Web/authorization tests: byte-range parsing (open/closed/suffix/invalid),
   unauthorized/forbidden IDs, MIME/headers, revocation after delete,
   `tests/web.rs`/`tests/authorization.rs`.
3. Storage/GC tests: video blob cleanup and metadata; no temp files after
   failed playback/transcode.
4. If transcoding is selected: worker tests with a fake encoder command for
   success, timeout, non-zero exit, cancellation, queue bound and cleanup; an
   opt-in smoke with a real encoder in CI/local.
5. Desktop viewer tests (`tests/ui.rs`): action availability, error reporting,
   no path/MSRV issues on non-desktop builds; screenshot if UI changes.

## Design

- Write the ADR first; then implement the smallest seam that satisfies it
  (stream endpoint + viewer action, plus worker only if chosen).
- Keep all video processing outside the workspace lock and off the UI thread;
  reference blobs by validated id only.
- Do not add a mandatory heavy codec/player dependency to the server-only
  build; if an embedded player is selected, gate it behind platform/optional
  features and verify `--no-default-features` remains clean.

## Plan

- [ ] Write and accept the playback/transcoding ADR before implementation.
- [ ] Add failing tests for range streaming/auth and viewer actions.
- [ ] Implement the chosen playback path and optional transcode worker.
- [ ] Update `docs/operations/deployment.md`, `docs/requirements.md`, `docs/api-contract.md`
  and documentation checks.

## Verification

- ADR accepted; streaming range/auth tests, viewer tests, cleanup tests and
  optional transcode worker tests pass.
- Server-only build remains free of heavy playback dependencies unless the ADR
  explicitly makes them optional/feature-gated.
