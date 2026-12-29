# Spec 349 - Shared server media validation and authenticated upload endpoint

Move the image validation/normalization rules out of the desktop-only UI module
into a transport-neutral module that both the desktop and the server can use,
and expose an authenticated upload endpoint so browser and other API clients
enforce exactly the same media policy: 5 MB cap, WebP 90% (lossless 1-bit PNG
exception), sanitized SVG/SVGZ and canonical workspace-page-date names.

## Purpose and scope

- Extract the media validation/naming seams (spec 169, 342, 346) into a core
  module usable with `--no-default-features` and by the server.
- Add an authenticated media upload endpoint that accepts raw image bytes
  (within a dedicated body cap above the normal JSON/v2 limit), validates and
  normalizes them, enforces the workspace upload quota, stores the asset and
  returns a safe asset descriptor.
- Keep the desktop's existing validation, transformation, naming and legacy
  asset decoding behavior unchanged.
- Out of scope: video (spec 351), transcoding beyond the existing image rules,
  browser viewer UI (spec 350), arbitrary server-side URL fetching for uploads
  (clients fetch/submit bytes; the existing desktop clipboard-link path keeps
  its SSRF checks).

## Evidence

- `src/ui/image_asset.rs` sits behind the `desktop` feature and mixes egui
  texture handling with pure validation; `image`, `image-webp` and `resvg`
  dependencies are optional desktop dependencies.
- `docs/security/upload-security.md` states the `/app` upload endpoint must reuse the
  same validator; spec 346 records the current media policy and naming seam.
- `src/server/web/mod.rs` caps the generic Axum body at 2 MiB and v2 limits are
  lower; an image up to 5 MB needs its own bounded upload path.
- Existing upload quota/metrics helpers (`upload_usage`,
  `upload_quota_remaining`) and file upload tests live in the server and
  `tests/comments.rs`/`tests/web.rs`.

## Acceptance criteria

- Given a corpus of image inputs (PNG, JPEG, GIF, WebP, AVIF, 1-bit PNG, SVG,
  SVGZ), when validated through the shared core module, then results match the
  spec 346 policy and names exactly as the desktop tests require before the
  move.
- Given a signed-in client with a valid session and content within 5 MB, when
  it uploads an image to the media endpoint, then the stored asset is
  normalized/sanitized with the canonical name (workspace breadcrumbs + page +
  date + collision suffix) and the response contains its id/name/MIME/size.
- Given an unauthenticated request, an invalid/unsafe image, a file over 5 MB
  or a malformed SVG/SVGZ, when it is uploaded, then it is rejected before
  storage with the documented error envelope/status and no partial asset is
  left behind.
- Given the workspace upload quota would be exceeded, when an upload is
  attempted, then it is rejected with the existing quota error and metrics do
  not count a partial file.
- Given a request body larger than the media body cap, when it reaches the HTTP
  adapter, then it is rejected at the transport limit without decoding the
  whole payload.
- Given a valid upload from a remote client, when the asset is read back, then
  it is served/stored as bytes with the correct safe MIME/extension and cannot
  escape the workspace asset directory or contain an executable SVG payload.
- Given the server is built with `--no-default-features`, when media validation
  is compiled, then it does not pull in egui/eframe; desktop builds still share
  the same core rules rather than a forked copy.
- Given legacy assets already stored as PNG/base64, when loaded through the
  desktop, then decoding still works and new uploads follow the new policy.

## Test scenarios (written before implementation)

1. New shared media test target (`tests/media.rs` or existing image-focused
   suite) covering every format, 5 MB limit, 1-bit PNG preservation, SVG
   sanitization/rejection, name canonicalization, collision suffixes and
   malformed input.
2. `tests/web.rs`: upload endpoint authentication, status/envelope, over-cap
   rejection, unsupported media, quota exhaustion, safe storage and download.
3. `tests/authorization.rs`: upload allowed/denied by role and page/workspace
   scope; no cross-workspace access to stored assets.
4. Architecture/build check: `cargo test --no-default-features` and
   `cargo build --no-default-features --bin ion-of-notes-server` compile the
   shared media module without desktop dependencies; existing desktop image
   tests pass unchanged.
5. Regression tests for upload metrics/GC and canonical names.

## Design

- Create a core media module (for example `src/media.rs` or
  `src/media/*`) owning pure validation/encoding/sanitization/naming and
  byte-level asset types; UI texture/egui code stays in `ui/image_asset.rs` as
  a thin adapter over it.
- Make the media dependencies available to the server build through a
  non-UI feature or always-on core dependency where appropriate, respecting
  the optional-dependency and advisory rules.
- Give the upload route an explicit body limit (5 MB payload + bounded
  framing), authenticate with the existing bearer/session seam, resolve the
  current workspace/page for naming, and store through the existing upload
  storage/quota machinery or a dedicated asset table chosen in the spec
  implementation. Update `docs/api-contract.md` and `docs/data-model.md`.
- Do not add server-side arbitrary URL fetching in this spec; clipboard/link
  fetch stays a desktop client action with its existing private-address rules.

## Plan

- [ ] Add failing tests for the shared media module and upload endpoint.
- [ ] Extract pure validation/naming from `ui/image_asset.rs`; re-point
  desktop callers and keep existing tests green.
- [ ] Add storage/quota integration, route policy, CORS/CSP-safe response and
  body-cap handling.
- [ ] Update docs (`upload-security.md`, `api-contract.md`, `data-model.md`,
  `requirements.md`) and test commands.

## Verification

- Shared media tests, `tests/web.rs`, authorization/quota tests and full core
  gate pass; server-only build succeeds without eframe/egui.
- Uploads reject bad/oversized/unsafe input before persistence; valid uploads
  round-trip with canonical names; desktop behavior is regression-tested.
