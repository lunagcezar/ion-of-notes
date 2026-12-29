# Spec 0677 — Exercise Linux + Android multi-node redundancy and failure operation

## Purpose and evidence

The user requested exercising multi-node redundancy with Linux and Android
servers, defining what happens when one node/IP goes offline, and the client
failover UX (spec 0674). The Android server packaging (spec 0673) and physical
device tooling (spec 0675) make a real device node possible.

## Scope

- Add `scripts/smoke_android_node.py` and bilingual wrappers
  `scripts/bash/smoke-android-node.sh` /
  `scripts/powershell/smoke-android-node.ps1`.
- The rehearsal builds/accepts Linux and Android aarch64 server binaries with
  `postgres,redis` features, starts disposable PostgreSQL 16 and Redis 7
  containers on loopback, pushes the Android server to `/data/local/tmp`,
  bridges PostgreSQL/Redis with `adb reverse` and HTTP with `adb forward`, and
  runs both nodes as `multi-node-self-hosted` with unique node IDs and
  PostgreSQL `cluster_content_objects` content (no shared filesystem mount).
- Verify cross-node auth/revocation, page create/edit/title convergence,
  Android-seeded CRDT with Linux REST replacement, 512 KiB media upload full
  and 206 range read on Android plus PostgreSQL content row, then stop/restart
  each node in turn and verify the surviving node keeps serving writes and the
  restarted node returns them.
- Document operation when a node/IP is offline, the failover semantics (client
  endpoint pool + last-good endpoint, shared PostgreSQL/Redis requirement,
  PostgreSQL content alternative) and rehearsal evidence.

## Acceptance criteria

- Script fails without ADB device/Docker or build prerequisites and always
  cleans containers, node processes, reverse/forward tunnels and remote temp
  files; summary/logs stay under `target/android-node/`.
- Physical run on `SM-X230` (Android 17/API 37) passes all scenarios; both
  bash and PowerShell wrapper invocations pass.
- Docs record exact offline behavior, commands and evidence paths; parity/docs
  tests enforce the script pair and documented commands.

## Test scenarios

New assertions in `tests/docs.rs::scripts_are_grouped_by_language_with_bilingual_counterparts`
for the rehearsal pair, required scenario markers and docs; real device
rehearsal execution.

## Verification

- `bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP
  --linux-binary target/debug/ion-of-notes-server --android-binary
  dist/android-arm64-v8a/ion-of-notes-server --skip-build` passed: all 10
  scenarios including `android-offline-linux-serves`, `android-restart-recovery`,
  `linux-offline-android-serves`, `linux-restart-recovery`; summary under
  `target/android-node/summary.json`.
- `pwsh -File scripts/powershell/smoke-android-node.ps1 -Serial RXGL80HHHSP
  -Profile debug -SkipBuild` passed (recorded below).
- `cargo test --offline --no-default-features --test docs --test android`
  passed.
