# Spec 418 — Asynchronous remote account mutations and semantic boundary checks

## Purpose and evidence

Resolve R7-10. Password change/reset and registration still perform blocking
ureq calls on the egui thread through composition-root passthroughs; the
boundary guard is lexical only and media worker leaks `RequestTransport`.

## Acceptance criteria

- Remote password change/reset and invited registration run on background jobs with typed results, session/connection ownership checks, duplicate prevention and shutdown/cancellation policy like connect/video uploads.
- Command handlers never perform blocking network I/O; boundary enforcement checks semantic rules (no transport/RequestTransport/CollabTransport in UI, no blocking I/O in handlers) and tests fail if passthroughs are added.
- UI responsiveness tests with paused HTTP transport verify frames remain interactive during password/register operations and results apply only to the originating session.
- Media operation worker no longer exposes `RequestTransport` generic in UI code.

## Test scenarios (written before implementation)

- `tests/remote.rs` / `tests/ui.rs` — delayed password/reset/registration responsiveness and session ownership.
- `tests/architecture.rs` — semantic boundary guard.

## Design

Add detached remote job descriptors/results for account operations in composition root, poll on frames with session ownership, move worker execution behind typed client methods, and extend architecture tests with behavioral/response evidence.

## Plan

- [x] Add async account operation workers and session checks.
- [x] Remove UI generic transport leak.
- [x] Add responsiveness/architecture tests.

## Verification

- Green, `cargo test --locked --features desktop --test remote remote_password`,
  `remote_registration`, and `cargo test --locked --no-default-features --test architecture`.
- Password change/reset and invited registration run on named background jobs
  returning typed outcomes. UI handlers only queue/poll jobs, reject duplicate
  requests, cancel on disconnect/logout/close and ignore results after the
  originating session changes. UI code no longer names transport traits; the
  media worker uses the concrete `Client<DesktopApi>` boundary, and the
  architecture guard rejects blocking I/O or account passthroughs in handlers.
