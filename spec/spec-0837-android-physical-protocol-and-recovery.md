# Spec 0837: Complete Android physical protocol and recovery rehearsal

## Purpose and scope

Close R32 Android validation follow-up. Extend the physical smoke script with
a `--protocol` lifecycle matrix (background/resume, rotation, cold force-stop
relaunch, screenshot/logcat assertions), connect it to the historical full
protocol evidence (specs 0679/0680), and rerun the current R32 APK plus the
Linux+Android PostgreSQL/Redis operational recovery rehearsal with preserved
logs and evidence binding.

## Evidence used

- R32 §9 finding that the R31 summary still listed manual protocol pending even
  though the physical tablet had been used.
- Existing full physical protocol evidence under `target/android/physical/`
  from specs 0679/0680 and automated smoke script from spec 0675.

## Acceptance criteria

- **Given** `smoke-android-physical.sh --protocol`, **then** background resume,
  rotation and force-stop/relaunch are executed with screenshots and checked;
  failures or runtime panics fail the script.
- **Given** the current R32 APK, **then** clean install, first frame, lifecycle
  protocol and logcat checks pass on the physical SM-X230 tablet.
- **Given** the Linux+Android Redis/PostgreSQL rehearsal, **then** cross-node
  auth/pages/CRDT/media, both outage directions, shared quota and preserved
  panic-free logs pass on the current binaries.
- **Given** evidence binding, **then** the final package and rehearsal/summary
  hashes are recorded for the final code commit (spec 0838).

## Test scenarios

- `tests/android.rs` physical script/document contract tests.
- `bash scripts/bash/smoke-android-physical.sh --serial RXGL80HHHSP --apk dist/android-arm64-v8a/ion-of-notes.apk --output target/android/physical/r32-final --skip-build --protocol`
- `bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --profile debug --output target/android-node-r32-final --skip-build`

## Plan and task list

1. Add automated lifecycle protocol flags/checks and document evidence.
2. Commit final R32 code, build the Android package from the clean commit,
   run physical protocol and operational recovery rehearsal and bind evidence.
3. Record results in spec 0838 ledger/evidence.

## Verification

- Script/document contract tests pass; final clean-source APK and
  Linux+Android rehearsal results are recorded under spec 0838/evidence.
