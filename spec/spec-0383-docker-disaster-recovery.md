# Spec 383 — Docker disaster-recovery rehearsal

## Purpose and evidence

The sixth review found that the Docker rehearsal restored SQLite without the
external upload directory. Exercise the released container image and the full
backup contract with fresh data, independent storage and a server restart.

## Acceptance criteria

- Given a disposable SQLite server, when preparing the rehearsal, then create
  two authenticated accounts, a shared page with multiple versions and a
  comment, an inline database, an image and a stored video.
- Given an offline backup of the source volume, when restoring, then reject an
  invalid database and a bundle with missing media without leaving a target.
  Recover the valid bundle into an independent volume with the source removed.
- Given a recovered server, when both accounts reconnect, then their access,
  the page, history, comments, database and media remain usable. A further
  edit survives another restart and a second backup includes the original media.
- Given a scheduled run or release, when CI runs the rehearsal, then a failure
  prevents the recovery gate from passing.

## Test scenarios

- Guard both local script entry points, the CI schedule and the release gate
  with a deployment integration test before changing the scripts.
- Run the same cross-platform rehearsal against the production Docker image.

## Plan

- [x] Record the failing deployment contract.
- [x] Implement the shared rehearsal and update the two wrappers and CI.
- [x] Run the deployed artifact and record outcomes.

## Verification

- Red, `cargo test --locked --no-default-features --test deployment docker_recovery_rehearses_complete_bundles_before_release`
  — the test failed because the complete recovery scenario was missing.
- Green, `cargo test --locked --no-default-features --test deployment` — 12 passed.
- `docker build -t ion-of-notes-server:spec-383 .` — production image built
  with the Linux Docker engine on Windows.
- `./scripts/powershell/smoke-backup-restore.ps1 -Image ion-of-notes-server:spec-383 -SkipBuild`
  — passed through a fresh restore, restart and second bundle. Preliminary
  runs identified required fields in the page create and update requests. The
  shared harness now sends the page draft and the returned page DTO.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 470 core
  tests, 187 desktop tests and Markdown validation passed.
