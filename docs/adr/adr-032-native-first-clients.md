# ADR-032 — Native-first clients and retirement of the web editor

## Status

Accepted (2026-12-29, spec 0664). Supersedes the document-editor scope of
ADR-020; `/app` editing is retired in favor of a minimal administrative portal.

## Context

The browser editor duplicates a subset of document editing (page creation,
text blocks, search, image/video upload, real-time reloads and browser push)
without reaching E2EE parity. A server that stores ciphertext also serves the
JavaScript that would decrypt it, weakening the E2EE trust boundary and
creating a permanent second product surface. The project is self-hosted,
native-first (desktop Rust/egui, progressive Android), and can abandon
unreleased web editing convenience.

## Decision

1. Native clients own document editing, search, content uploads, CRDT
   collaboration, E2EE keys/MLS operations and decryption. No browser route
   receives recovery keys, private keys, plaintext export or cryptographic
   device approval.
2. The server serves only a small, server-controlled **administrative portal**
   for account/session management, invite registration, email verification,
   password reset, basic member/listing administration, server operational
   status and client download/redirect links. It uses minimal plain
   HTML/CSS/JS with no bundler and talks only to public `/api/v2` account and
   admin-safe endpoints.
3. Account and authentication links move to dedicated routes:
   `/account`, `/auth/verify-email`, `/auth/reset-password`, `/invite`,
   `/download`, `/admin`; `/app` redirects to the native-client download/admin
   portal only as a transition alias.
4. The web document editor, page tree, blocks editor, search UI, page media
   uploads, PWA manifest/install flow and browser push service worker are
   retired. Server APIs used by native/mobile clients remain.
5. The admin portal does not become `ion-web` crate; it stays a small module in
   the Axum adapter and is not a document client.

## Consequences

- One editing implementation remains (native Rust), reducing duplication and
  test surfaces.
- Existing account/auth links keep working through dedicated routes, and
  native clients keep the documented REST/WebSocket API.
- The native Android client gains priority for mobile E2EE use.
- If a browser document client is ever needed, it must be distributed
  independently from the data server under a new ADR.
