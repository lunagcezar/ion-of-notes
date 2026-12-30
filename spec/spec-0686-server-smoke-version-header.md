# Spec 0686: Server smoke sends the required v2 version header

## Purpose and scope

Close R20-08. `scripts/bash/smoke-server.sh` authenticated and then requested
`/api/v2/workspace` without `ion-of-notes-version`, so the official release
smoke failed with `400 missing_version` even though the server behaved
correctly.

## Evidence used

- R20-08 release reproduction: `bash scripts/bash/smoke-server.sh` failed at
  `/api/v2/workspace` with `missing_version`; adding the version header made
  the full restart/persistence smoke pass.

## Acceptance criteria

- **Given** the headless release server, **when**
  `bash scripts/bash/smoke-server.sh` runs, **then** `/api/v2/workspace`
  receives `ion-of-notes-version: 2026-11-08` and the smoke completes.
- **Given** the PowerShell counterpart, **then** it keeps sending the same
  required header.

## Test scenarios

- `tests/deployment.rs`: `server_smoke_scripts_send_the_v2_version_header`
- Live command: `bash scripts/bash/smoke-server.sh --skip-build`

## Verification

- `bash scripts/bash/smoke-server.sh --skip-build` -> `SMOKE PASSED`
- `cargo test --no-default-features --test deployment server_smoke_scripts_send_the_v2_version_header`
