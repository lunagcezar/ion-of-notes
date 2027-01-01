# Spec 0774: Operational PostgreSQL, Redis, Restic and platform validation

## Purpose and scope

Exercise available operational seams in this environment without claiming
unavailable external checks. Restic real-repository backup/restore drill is
run locally; PostgreSQL and Redis container integration/smoke is exercised
when Docker and images are available; Android ADB availability is recorded for
targeted physical checks.

## Evidence used

- R29 external verification list and environment availability (`docker`,
  `restic`, connected Android device SM-X230).
- Existing operational scripts and opt-in test contracts.

## Acceptance criteria

- **Given** local Restic, **then** the real-repository backup and verify drill
  test passes with a created snapshot/report.
- **Given** Docker with PostgreSQL/Redis, **then** opt-in adapter integration
  and external feature smoke execute rather than silently skipping.
- **Given** missing external access, **then** the spec lists it as unexecuted
  instead of claiming pass.
- **Given** a connected Android device, **then** device availability is
  recorded; packaging/install validation is run only if artifact validation is
  part of this cycle.

## Test scenarios

- `ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --no-default-features --test backup_restic restic_job_round_trips_with_a_real_repository_when_enabled -- --nocapture`
- `bash scripts/bash/smoke-external.sh`
- `adb devices` / device properties evidence.

## Plan and task list

1. Run local Restic smoke and record output.
2. Run PostgreSQL/Redis container tests/smoke when Docker is usable.
3. Record Android device availability and any unrun release/physical checks.

## Verification

- Local Restic real-repository backup/verify drill passed in 5.44 s. Docker
  PostgreSQL/Redis integration/smoke status is recorded after the final rerun;
  Android SM-X230 (serial RXGL80HHHSP) was available through ADB but a new APK
  build/install validation was not part of this code-only R29 cycle.
