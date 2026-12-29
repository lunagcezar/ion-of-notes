# Spec 350 - Browser `/app` media upload integration

Let signed-in users of the embedded browser UI at `/app` choose and upload an
image for page icons/illustrations using the shared server media endpoint from
spec 349, without weakening the existing `/app` no-framework, same-origin CSP
model.

## Purpose and scope

- Add a file input/upload control to the `/app` browser UI for replacing a
  page's image/icon asset where the web UI exposes page appearance, plus clear
  progress/error/status feedback.
- Submit bytes to the spec 349 endpoint with the session bearer token, display
  the returned validated asset safely, and persist the resulting asset
  reference through the existing page API.
- Keep the browser UI working with JavaScript disabled only to the extent it
  does today; no new external origins, inline scripts or CDN assets.
- Out of scope: drag-and-drop into document blocks (desktop feature), video
  upload/playback (specs 351/352), a full emoji/icon picker parity port,
  arbitrary remote URL paste into the browser uploader.

## Evidence

- `src/server/web/assets/app.html` and `app.js` are a minimal same-origin
  client; `app.js` already signs in with bearer tokens and saves pages/blocks.
- `docs/operations/deployment.md` documents the `/app` UI and its current limitations
  (including that WebSockets are not wired into it yet).
- `docs/security/upload-security.md` lists the browser `/app` upload endpoint as the
  remaining surface that must reuse the desktop validator; spec 349 creates the
  shared endpoint and spec 346 fixes the asset policy.
- `src/server/web/web_app.rs` serves static assets with security headers; tests
  assert CSP/static serving in `tests/web.rs`.

## Acceptance criteria

- Given a signed-in browser user on a page, when they choose a supported image
  file within 5 MB, then the UI uploads it to the media endpoint, shows a
  pending state and, on success, displays/updates the page's image using the
  returned asset without exposing the original filename as HTML.
- Given an oversized, invalid, unprotected SVG or otherwise rejected file, when
  selected, then the UI shows a localized error, keeps the previous page image
  intact and permits selecting another file.
- Given the browser is signed out or the session expires, when upload is
  attempted, then the request fails cleanly, the UI returns to the auth state
  and no partial asset/page update is applied.
- Given the browser UI loads `/app`, when the upload code runs, then no inline
  script, external origin or unsafe `innerHTML` interpolation of file names or
  URLs is introduced; CSP remains strict as tested by the Rust suite.
- Given an upload succeeds, when the page is reloaded, then the image reference
  is persisted through the normal page save path and renders again.
- Given browser push/preferences and existing login/search/page editing flows,
  when the new upload controls are added, then existing `/app` behavior remains
  intact and all new visible strings exist in the supported locales.

## Test scenarios (written before implementation)

1. `tests/web.rs`: `/app` HTML/JS assets contain the upload control and remain
   same-origin/CSP compliant; upload + page save round trip through HTTP
   endpoints using a valid small PNG fixture; rejected file cases return
   errors and leave page state unchanged.
2. `tests/web.rs` or `tests/media.rs`: end-to-end API flow for the browser
   upload (auth header, media endpoint, asset reference update, reload).
3. Manual/opt-in browser smoke documented in `docs/operations/deployment.md` (serve
   `--serve`, sign in, upload a PNG/JPEG/SVG, reload); no permanent external
   network test in the default gate.
4. Localization check for any new browser UI text, if the `/app` copy is
   localized through the existing catalog or remains English-only by design.

## Design

- Keep `/app` dependency-free: add a labelled `<input type="file"
  accept="image/*">` (or the exact supported MIME list) with a small JS handler
  that sends raw bytes via `fetch` with the `Authorization` header and handles
  progress/abort/error states.
- Render image previews via safe DOM APIs (`blob:`/same-origin URL or `<img
  src>` from the authenticated asset route) and avoid embedding untrusted
  strings into HTML.
- Reuse spec 349's endpoint; do not duplicate validation logic in JS (the
  browser may check size/extension for fast feedback only).
- Update `docs/operations/deployment.md`, `docs/requirements.md` and any `/app` asset
  documentation.

## Plan

- [ ] Add failing server/web tests for asset presence, CSP and end-to-end
  upload flow.
- [ ] Add `/app` upload control, JS handler, localized status/error display and
  safe preview/persistence.
- [ ] Verify same-origin security headers, quota errors and signed-out flow.
- [ ] Run `tests/web.rs`, `tests/media.rs`, documentation checks and the
  manual browser smoke.

## Verification

- New web tests pass with a real multipart/raw upload round trip and rejection
  cases; CSP tests remain green.
- `/app` still loads without external requests and existing web interactions
  pass; docs describe the supported formats and 5 MB limit.
