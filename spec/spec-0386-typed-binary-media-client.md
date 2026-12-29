# Spec 386 — Typed binary media client

## Purpose and evidence

Resolve sixth-review finding R6-10 for video playback. The worker still calls
`api_mut()` or `RemoteRest::download_media_blob` directly. Give the typed client
an optional media transport capability and keep raw bytes in the binary path.

## Acceptance criteria

- Given a recorded video, when a caller downloads it through `Client`, both
  the in-process desktop transport and authenticated HTTP transport return the
  original bytes.
- Given an invalid identifier, missing blob, invalid bearer or unusable HTTP
  response, when the client downloads it, then it reports the typed error and
  does not treat an error payload as video. Buffering respects the media limit.
- Given a desktop playback request, when the video worker runs, it downloads
  through `Client` and preserves the existing browser streaming route.

## Test scenarios

- Upload once through the local client, download through both adapters and
  compare exact media bytes. Verify missing content and bearer rejection.
- Exercise the existing real-listener and HTTP range and authorization suites.

## Plan

- [x] Observe the missing typed-client operation in the integration test.
- [x] Implement the optional binary contract and use it in the desktop worker.
- [x] Verify local and remote behavior before committing.

## Verification

- Red, `cargo test --locked --no-default-features --test remote typed_media_client_reads_the_same_binary_data_locally_and_over_http`
  — the test could not compile because neither transport exposed a typed
  client download.
- Green, `cargo test --locked --test remote --test web --test media --test release`
  — 49 passed. The real-listener tests compared bytes across adapters and
  rejected invalid bearers and non-video payloads. The existing HTTP range
  and recovery tests also passed.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 476 core
  tests, 187 desktop tests and Markdown validation passed.
