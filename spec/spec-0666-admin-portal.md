# Spec 0666 — Minimal administrative web portal

## Purpose and evidence

R19 recommended a minimal server-controlled portal instead of the browser
document editor: login/register invite, account/sessions, email links, member
and invite administration, operational status, client download information and
read-only device metadata, with no document/key/cryptographic operations.

## Scope

Serve the portal at `/`, `/account`, `/admin`, `/download`, `/auth/*` and
`/invite`; replace the tray-only local administration page with the portal;
provide server info links (`/health`, `/ready`, `/metrics`), read-only device
metadata, account/email/password/session management and member/invitation
administration. Keep `/app` as a temporary alias until spec 0667 removes the
old editor.

## Acceptance criteria

- `/` and `/admin` return the administrative portal with restrictive CSP and
  same-origin `portal.js`/`portal.css`.
- Portal includes login/register-invite, email verification/reset token flows,
  account/profile/session operations, member/invite administration, server
  status and read-only device metadata.
- Portal exposes no page/block/search/media/CRDT/editor/WebSocket/push/MLS/
  recovery/private-key/decryption operations and uses no `innerHTML`.
- Native tray `/admin` still contains "Server administration" and readiness
  links.
- Client distribution guidance lives on `/download`.

## Test scenarios

New `tests/web.rs::admin_portal_is_minimal_and_has_no_editing_or_key_operations`;
updated smoke test for root portal and `tests/server_tray` readiness; existing
account/web auth tests.

## Verification

`cargo test --offline --test web admin_portal --test smoke` and tray test
passed; docs gate passed.
