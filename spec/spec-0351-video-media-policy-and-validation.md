# Spec 351 - Video media policy, validation, naming and storage

Extend the media pipeline from spec 346 with a video branch: define the
accepted video formats and size limit, validate container/codec bytes without
decoding, assign the canonical media name and store the video as a referenced
blob rather than embedding large base64 data in workspace JSON.

## Purpose and scope

- Decide and document the default video policy in this spec: accepted
  containers (recommended initial set MP4 with H.264/AAC and WebM with
  VP8/VP9/Opus), a per-file limit (proposed 50 MB) and the existing workspace
  upload quota.
- Add a `ValidatedMedia`/media-kind seam that can hold image or video results
  without changing image rules from spec 346.
- Validate by bounded sniffing of container fields (ISO BMFF brands/track codec
  boxes, WebM/Matroska EBML elements) and reject spoofed, unsupported,
  encrypted/DRM or oversized inputs before storage.
- Use the same canonical `<workspace>-<page>-<subpage>-<YYYYMMDD>.<ext>` naming
  and collision suffixes, with `.mp4`/`.webm` matching the validated kind.
- Store video bytes through a bounded file/asset store and keep a small
  workspace reference (id/name/MIME/size/dimensions/duration metadata), so
  workspace JSON/SQLite snapshots do not carry embedded video payloads.
- Out of scope: playback, thumbnails and transcoding (spec 352), streaming
  range serving (defined there), video from browser `/app` (follow-up after
  playback), DRM, direct capture from camera.

## Evidence

- Spec 346 explicitly reserves a future video path in the media-neutral
  validation/naming seam and `src/ui/image_asset.rs` mentions future video.
- The existing image pipeline rejects anything over 5 MB before decode and
  stores assets as base64 `ImageAsset` values; that representation is unsuitable
  for 50 MB videos.
- The server already has upload storage, quota, GC and metrics for files
  (`upload_usage`, `upload_quota_remaining`, `tests/comments.rs`).
- `docs/data-model.md` and `docs/security/upload-security.md` define current asset and
  upload storage contracts.

## Acceptance criteria

- Given a valid MP4 (H.264/AAC) or WebM (VP8/VP9/Opus) within the documented
  size cap and quota, when it is submitted, then validation succeeds, a
  canonical `.mp4`/`.webm` name is produced and the bytes are stored as a
  workspace-scoped video asset with metadata accessible through the API.
- Given an input over the documented video limit, when validated, then it is
  rejected before reading/storing the full payload; the error names the limit.
- Given a file whose extension/MIME claims MP4/WebM but whose magic bytes or
  container/codec structure are unsupported, malformed, truncated or a
  different container, when validated, then it is rejected with a safe error and
  nothing is persisted.
- Given a browser/desktop image upload path, when a video file is offered to
  the image pipeline or vice versa, then each path rejects the other kind and
  the existing image policy/tests remain unchanged.
- Given a stored video, when the workspace is saved and reopened through JSON
  and SQLite (and PostgreSQL when enabled), then only its reference/metadata is
  persisted and the video bytes still resolve; no video payload is placed in
  the workspace snapshot/sync log.
- Given a failed store validation or quota rejection, when the upload ends,
  then no orphan blob remains and upload metrics reflect only committed bytes.
- Given a deleted or unreferenced video, when the existing garbage-collection
  path runs, then the blob is reclaimable; a still-referenced video is
  preserved.

## Test scenarios (written before implementation)

1. New media tests: valid minimal MP4/WebM fixtures accepted, wrong
   extension/MIME/magic/brand/codec rejected, encrypted/DRM markers rejected,
   size cap enforced before full buffering, canonical names and collisions.
2. Persistence tests (`tests/store.rs`, `tests/sqlite_store.rs`,
   `tests/postgres_store.rs` when enabled): video reference metadata round
   trip; no bytes in JSON snapshot; legacy workspaces unaffected.
3. Server/web tests: upload endpoint quota/metrics/GC, authenticated asset
   metadata read, deleted asset rejection.
4. Desktop image regression suite: existing image validation/naming unchanged;
   media kind exhaustiveness covered.
5. Documentation/contract checks: `api-contract.md`, `data-model.md`,
   `upload-security.md` describe the video policy and limits.

## Design

- Extend the spec 349 shared media module with a separate video validator that
  returns metadata plus bytes and does not decode frames; keep image encoding
  untouched.
- Introduce or reuse a blob/upload store keyed by workspace and asset id; make
  references serializable and versioned, with migration from no-video
  workspaces.
- Decide the exact limits/formats in this spec before coding and record them in
  `docs/requirements.md`, `docs/security/upload-security.md` and constants with tests;
  keep the limit configurable only if an operator override is justified.

## Plan

- [ ] Write failing tests for video sniffing/naming, storage references,
  quota/GC and image regression.
- [ ] Implement the video validation/metadata module and storage reference
  model.
- [ ] Wire the upload path and persistence adapters; update API routes and
  contract docs.
- [ ] Document the video policy and run core, store, web and media gates.

## Verification

- Media tests cover accepted/rejected fixtures, limits and naming; all image
  tests stay green.
- Workspace round trips contain no embedded video bytes; quota, GC and
  persistence tests pass across JSON/SQLite and optional PostgreSQL.
- Docs and contract tests pass.
