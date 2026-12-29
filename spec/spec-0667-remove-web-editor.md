# Spec 0667 — Remove web editor, search and content upload

## Purpose and evidence

ADR-032 retired browser document editing. Keeping `/app` editor assets
continued to ship page tree, blocks, search, image/video upload and WebSocket
reload code with no E2EE parity and no product need.

## Scope

Delete `app.html`, `app.js` and `app.css`; remove `/app.js` and `/app.css`
routes; redirect `/app` temporarily to `/admin`; keep only the administrative
portal. Remove web editor UI assertions and replace them with retirement tests.
Update architecture, API contract and requirements to describe the portal.

## Acceptance criteria

- `/app.js`, `/app.css` and `/app.html` are not served; `/app` redirects to
  `/admin`.
- The portal has no page tree, block editor, search box, media upload controls,
  CRUD page handlers or WebSocket reload code.
- Existing server APIs for native clients remain unchanged.
- Architecture and docs tests enforce asset security and current portal docs.

## Test scenarios

New `tests/web.rs::browser_editor_routes_are_retired_and_app_redirects_to_portal`;
updated architecture/docs asset checks; existing portal tests.

## Verification

`cargo test --offline --test web --test architecture --test docs` passed
(29 web, 24 architecture, 17 docs tests).
