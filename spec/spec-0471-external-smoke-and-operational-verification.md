# Spec 471 — External-image command override and operational smoke verification

## Purpose and scope

Fix the external-store container command discovered while executing the
pending PostgreSQL/Redis operational smoke, and record the operational
verification runs performed after the twelfth-review remediation. The
container image default command includes `--database /data/ion-of-notes.sqlite3`;
`compose.external.yml` and `scripts/powershell/smoke-external.ps1` now override it with
`--serve 0.0.0.0:8787` so the configured PostgreSQL URL is authoritative
instead of rejected as a conflicting database selection. This spec records
local Docker and Android emulator verification; independent multi-node
runtime verification remains pending per spec 470 and still requires the
production shared coordination adapters.

## Evidence

- Initial `scripts/powershell/smoke-external.ps1` run built the external image and passed
  both adapter integration test crates, but the server container exited with
  `conflicting database selection: --database and the configured backend
  disagree`.
- `Dockerfile` default `CMD` passes `--database`; neither
  `compose.external.yml` nor the smoke script overrode it.
- After the override, `scripts/powershell/smoke-external.ps1` passed end to end, including
  `/ready`.
- `scripts/powershell/smoke-backup-restore.ps1` passed the complete Docker backup/restore
  rehearsal including a post-recovery edit and second backup.
- `scripts/powershell/smoke-android.ps1 -Avd Samsung_Galaxy_Tab_A11_Plus` built and
  installed the x86_64 APK and captured runtime smoke evidence in
  `target/android/smoke/summary.json` (status `runtime-smoke-captured`).

## Acceptance criteria

- Given `compose.external.yml`, then the container command omits the default
  SQLite `--database` argument and serves with `--serve 0.0.0.0:8787`.
- Given `scripts/powershell/smoke-external.ps1`, then its external server container uses
  the same command override and reaches ready state with populated
  PostgreSQL/Redis URLs.
- Given deployment tests, then the external command override is asserted so it
  cannot regress.
- Given operational verification evidence, then spec and docs state exactly
  what was run (Docker external smoke, Docker backup/restore rehearsal,
  Android emulator smoke) and what remains pending (independent multi-node
  runtime/operational rehearsal, physical Android device/IME/accessibility).

## Test scenarios (written before implementation)

1. `tests/deployment.rs`
   `external_store_override_builds_the_matching_server_and_requires_both_urls`
   requires the external compose command override and smoke-script override.
2. `pwsh -File scripts/powershell/smoke-external.ps1` runs PostgreSQL/Redis adapter tests,
   builds the external server image and verifies `/ready`.
3. `pwsh -File scripts/powershell/smoke-backup-restore.ps1` runs the Docker
   backup/restore/restart rehearsal.
4. `pwsh -File scripts/powershell/smoke-android.ps1 -Avd Samsung_Galaxy_Tab_A11_Plus`
   builds/installs/launches and captures emulator smoke evidence.

## Verification recorded (2026-12-21)

| Check | Result |
| --- | --- |
| External PostgreSQL/Redis smoke | Passed (adapter tests + external image + `/ready`) |
| Docker backup/restore rehearsal | Passed (`BACKUP/RESTORE SMOKE PASSED`) |
| Android tablet emulator smoke | Passed (`runtime-smoke-captured`, PID alive, status ok) |
| Independent multi-node rehearsal | Pending (production shared adapter wiring and spec 470 plan) |
| Physical Android device/IME/accessibility | Pending |

## Plan / tasks

- [x] Fix external compose and smoke-script command override.
- [x] Guard the override in deployment tests.
- [x] Re-run external PostgreSQL/Redis smoke.
- [x] Run Docker backup/restore rehearsal and Android emulator smoke.
- [x] Update deployment/testing/Android notes, ledger and changelog.
