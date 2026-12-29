# Spec 393 — Behavioral enforcement of client and UI boundaries

## Purpose and evidence

The sixth review (§8, §10) found that the UI still reached through the typed
client abstraction for detached remote work, and recommended evolving the
structural architecture checks toward behavioral guarantees.

## Acceptance criteria

- Given a desktop media, account or remote worker operation, when the UI asks
  for detached remote work, then the application composition layer creates the
  authenticated client and the UI never names `RemoteApi`/`RemoteRest` or calls
  binary transport methods directly.
- Given the UI source tree, when the architecture suite runs, then transport
  types, tokens, `.rest()`, `.api_mut()` and binary media endpoints are absent,
  and renderer submodules do not depend on the desktop application, transport
  or server types.
- Given a typed binary media download, when the client runs, then it validates
  video IDs before transport and forwards the session bearer token through the
  typed contract.
- The architecture documentation maps each structural rule to its behavioral
  guarantee and regression evidence.

## Test scenarios (written before implementation)

- `tests/architecture.rs` — `ui_stays_behind_the_typed_client_boundary`.
- `tests/client.rs` — `typed_video_download_validates_ids_and_forwards_the_bearer_token`.
- Existing `tests/remote.rs` media parity and `tests/ui.rs` rendering suites
  remain the runtime behavior checks.

## Design

Add detached-remote helpers on `DesktopApi` in the composition root
(`with_remote_client`, `spawn_remote_job`, `spawn_remote_logout`, password
helpers) and route the UI media worker, remote worker and account controller
through them. Keep local-only server inspection where the desktop legitimately
cooperates with its in-process adapter for storage readiness, and document that
exception. Add the source-boundary guard and the client bearer regression.

## Plan / tasks

- [x] Move detached remote client creation to the composition root.
- [x] Remove transport types and direct binary calls from `src/ui`.
- [x] Add architecture and client behavior regressions.
- [x] Document the structural-to-behavioral guarantee map and commit.

## Verification

- Green, `cargo check --locked --all-targets`.
- Green, `cargo test --locked --test architecture ui_stays_behind_the_typed_client_boundary`.
- Green, `cargo test --locked --test client typed_video_download_validates_ids_and_forwards_the_bearer_token`.
- Green, `cargo test --locked --features desktop --test remote --test app`; the
  desktop UI suite passed apart from one pre-existing debounce timing test that
  passed when rerun alone (`close_flushes_pending_typing_before_the_debounce_elapses`).
