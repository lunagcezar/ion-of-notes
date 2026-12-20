# Spec 436 — Android network runtime

## Purpose and evidence

The sixth review requires testing sign-in, interrupted connectivity and
reconnection on the Android runtime. Use a disposable API server and the
native tablet build through the normal Settings flow.

## Acceptance criteria

- Given a local API server reachable from the tablet, when the user signs in,
  then the client opens the server workspace.
- Given an established session, when the test server stops and starts again
  with the same database, then the client can receive subsequent server changes
  without signing in again.

## Test scenarios

- Install and launch the native tablet build on a disposable API 36 AVD.
- Sign in against an isolated SQLite-backed server on a loopback port exposed
  through `adb reverse`.
- Stop and relaunch the test server. Send a Yrs text update to the open page
  from a second authenticated WebSocket and verify it appears on the tablet.

## Plan

- [x] Exercise the native login and reconnection paths.
- [x] Record the result and run the quality gate.

## Login regression

The tablet received `missing or malformed bearer token` after submitting
valid credentials. On an auth-enabled server, the workspace request used
to determine the realtime workspace must carry the newly issued session.
The real-listener login test opens the desktop client with the active token
and verifies that a revoked token can no longer open it.

## Verification

- Red: `cargo test --locked --no-default-features --test remote
  login_creates_a_session_and_logout_revokes_it` reproduced the missing bearer
  failure when composing the desktop client after login.
- Green: the same test passed using the authenticated `Client::workspace`
  request. The new session opens the workspace and the revoked session fails.
- Native smoke: from an API 36 x86_64 tablet AVD, forward the guest loopback port
  with `adb -s <serial> reverse tcp:8787 tcp:18786`. Start an isolated SQLite
  server at `127.0.0.1:18786` and sign in from **Settings › Server**. A page
  seeded through the API appeared in the tablet sidebar. Stop the loopback
  server, confirm `/ready` is unreachable, then start it with the same
  database. Open an authenticated WebSocket as a second client, sync `p-home`
  and send a `crdt_update` that prepends `Peer update received.` to `block:h3`.
  The first Android process displayed it without an additional sign-in.
- The native run saved before, during, and after frames under
  `target/android/review6-evidence/`. The final peer edit appears in
  `44-peer-edit-after-reconnect.png`. The emulator and loopback server are
  required only for the native smoke.
