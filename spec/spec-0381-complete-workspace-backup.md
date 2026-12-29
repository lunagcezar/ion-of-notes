# Spec 381 — Complete SQLite workspace backup

## Purpose and evidence

Resolve sixth-review finding R6-01. `--backup` uses `VACUUM INTO`, which
includes embedded image assets, accounts and history but omits external upload
bodies. This spec adds an offline workspace bundle for single-node SQLite.
Stop every process writing the database or upload directory before creating it.

## Acceptance criteria

- Given a stopped SQLite workspace, when the server CLI creates a workspace
  bundle, then it includes the database snapshot and every completed upload
  referenced by that snapshot. The manifest records format and schema versions,
  workspace revision, creation time, sizes and SHA-256 digests.
- Given a valid bundle, when the operator restores it to a fresh data directory,
  then the original image, video bytes, accounts and history survive reopening
  the workspace, including across a subsequent restart.
- Given missing or damaged content, when creation or restoration fails, then
  it leaves no published destination. An existing destination is preserved.

## Test scenarios

- Run the shipped server binary to capture and restore a SQLite workspace
  populated through the server, then compare the recovered media bytes and
  verify login and history twice.
- Remove one required source blob and reject the backup. Remove or replace a
  same-size byte sequence in a bundle and reject restoration.
- Restore again to an existing data directory and verify its contents survive.

## Plan

- [x] Record the CLI recovery test failing before implementation.
- [x] Add the bundle and explicit CLI verbs. Keep the existing database-only
  CLI for operational compatibility.
- [x] Verify the server binary and quality gate, then update deployment guidance.

Application-wide database and reference validation belongs to spec 382. The
container-level recovery rehearsal belongs to spec 383.

## Verification

- Red, `cargo test --locked --no-default-features --test release workspace_bundle_recovers_media_accounts_and_history`
  — the shipped server printed usage and exited nonzero on the new backup command.
- Green, `cargo test --locked --no-default-features --test release --test cli`
  — nine passed, including the shipped-binary backup and recovery test.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 466 core
  tests, 187 desktop tests and Markdown validation passed.
