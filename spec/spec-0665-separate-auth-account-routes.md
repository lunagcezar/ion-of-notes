# Spec 0665 — Separate account management and auth links from /app

## Purpose and evidence

Email verification/password reset links and the desktop browser-settings link
pointed to `/app`, which previously meant the document editor. Retiring the web
editor must not break these flows.

## Scope

Introduce dedicated `/account`, `/auth/verify-email`, `/auth/reset-password`,
`/invite`, `/download` and `/admin` routes backed by the minimal portal assets
(`portal.html`, `portal.js`, `portal.css`), update verification/reset email
links to `/auth/verify-email?token=` and `/auth/reset-password?token=`, and
point the desktop browser-settings link at `/account`. Keep `/app` while the
editor is retired in spec 0667.

## Acceptance criteria

- Dedicated account/auth routes return the portal with restrictive CSP and
  same-origin assets.
- Verification and reset emails contain the dedicated token URLs; token entry
  forms parse `?token=` (and legacy query names for compatibility).
- Invite links prefill registration/invite mode at `/invite`.
- Desktop preferences open `/account` rather than the retired editor.
- Portal uses DOM APIs only and has no inline scripts/external origins.

## Test scenarios

New `tests/web.rs::account_and_auth_links_use_dedicated_portal_routes`;
updated `tests/email_tokens.rs` link assertions.

## Verification

`cargo test --offline --test web account_and_auth --test email_tokens` passed;
docs gate passed.
