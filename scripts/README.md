# Scripts

Repository checks and operational scripts are grouped by language:

- [`powershell/`](powershell/) — `.ps1` scripts for Windows PowerShell and
  cross-platform PowerShell (`pwsh`).
- [`bash/`](bash/) — `.sh` scripts for Linux, macOS, WSL, Git Bash and CI.
- Shared Python helpers stay at the root of `scripts/`:
  `smoke_backup_restore.py`, `smoke_upload_persistence.py`,
  `smoke_multi_node.py`, `smoke_rolling_migration.py` and
  `smoke_android_node.py`.

Every script has a counterpart with the same base name in the other folder
(spec 0672). Both sides expose the same checks and operational flows; keep
them in sync when changing behavior. They are safe to run from the repository
root and do not modify tracked files.

## Check and quality scripts

| Pair (`powershell/` + `bash/`) | Purpose |
| ------- | ------- |
| `check-links` | Every relative Markdown link resolves to an existing file. |
| `check-mermaid` | Every Mermaid fence is closed and starts with a recognized diagram type. |
| `check-tables` | Every Markdown table has a consistent number of columns. |
| `check-docs` | Runs the three documentation checks above. |
| `check-tests` | Runs the core tests without the desktop stack, then the desktop UI tests, retains full logs under `target/gate-logs/` and prints the combined total. |
| `check-whitespace` | Fails on trailing whitespace or leftover conflict markers in changes since the merge base (or `ION_OF_NOTES_WHITESPACE_BASE`). |
| `quality` | Full gate: `cargo fmt --check`, committed-range whitespace, clippy, core + desktop tests with retained logs and documentation checks. |

## Smoke and operational scripts

| Pair (`powershell/` + `bash/`) | Purpose |
| ------- | ------- |
| `smoke-server` | Builds/runs the headless server with a temporary SQLite database and authenticates, checks health and the API, and reads the page after restarting with the same database. |
| `smoke-docker` | Opt-in Compose smoke: build, health, page write/read and volume persistence across recreate. |
| `smoke-backup-restore` | Opt-in Docker backup/restore rehearsal: server data, consistent backup, fresh-volume restore, history/credential/edit persistence and corrupt-backup rejection. |
| `smoke-external` | Opt-in disposable PostgreSQL/Redis integration and external-feature image `/ready` smoke. |
| `smoke-multi-node` | Multi-node container rehearsal: startup validation, cross-node auth/pages/CRDT/media, backup/restore, outages and rolling replacement. |
| `smoke-rolling-migration` | Cross-version rolling migration rehearsal with mixed-version writes and publication recovery. |
| `smoke-android-node` | Linux + Android server-node rehearsal over disposable PostgreSQL/Redis and `adb reverse`/`adb forward`: cross-node auth/pages/CRDT/media, either node offline/restarted and recovery evidence. |
| `backup-restic` | External online bundle + Restic/SFTP backup job (one-shot or loop); see `docs/operations/deployment.md`. |
| `backup-restic-maintenance` | Admin-only Restic integrity check and retention/prune with separate credentials. |
| `smoke-retention` | Disposable local Restic retention dry-run rehearsal. |
| `smoke-recovery` | Opt-in Linux recovery rehearsal for Restic/SFTP and PostgreSQL backup/restore. |
| `backup-postgres` | Verified PostgreSQL `pg_dump` + optional shared-content bundle with manifest/`COMMITTED`. |
| `restore-postgres` | Verify and restore a PostgreSQL multi-node bundle into fresh targets. |
| `smoke-images` | Builds and probes the default server image and read-only backup image. |
| `android-spike` | Android SDK/NDK preflight check. |
| `build-android` | Builds a signed NativeActivity APK for Android tablets. |
| `smoke-android` | Launches the APK in an emulator (or attached device) and captures smoke evidence. |
| `smoke-android-physical` | Clean-installs and launches the APK on a connected physical ADB tablet, checks process/logcat and records screenshot/summary evidence. |

## Packaging scripts

| Pair (`powershell/` + `bash/`) | Purpose |
| ------- | ------- |
| `package-linux` | Build/package the Linux client and server (native or `--docker-server` server image) with manifest, SHA256SUMS and archive. |
| `package-android` | Build/package the Android client APK and headless aarch64/x86_64 server executable. |
| `package-windows` | Build/package the Windows client and server `.exe` files natively, with MinGW-w64 cross-build or `--docker` toolchain. |

## Usage

From the repository root:

```powershell
pwsh -File scripts/powershell/quality.ps1
pwsh -File scripts/powershell/check-docs.ps1
pwsh -File scripts/powershell/check-tests.ps1
pwsh -File scripts/powershell/check-tests.ps1 -VerboseOutput
pwsh -File scripts/powershell/smoke-server.ps1
pwsh -File scripts/powershell/smoke-docker.ps1
pwsh -File scripts/powershell/smoke-backup-restore.ps1
pwsh -File scripts/powershell/backup-postgres.ps1
pwsh -File scripts/powershell/restore-postgres.ps1
pwsh -File scripts/powershell/backup-restic.ps1 --once
pwsh -File scripts/powershell/backup-restic-maintenance.ps1
```

```bash
bash scripts/bash/quality.sh
bash scripts/bash/check-docs.sh
bash scripts/bash/check-tests.sh
bash scripts/bash/check-tests.sh --verbose
bash scripts/bash/smoke-server.sh
bash scripts/bash/smoke-docker.sh
bash scripts/bash/smoke-backup-restore.sh ion-of-notes-server:local --skip-build
bash scripts/bash/backup-postgres.sh
bash scripts/bash/restore-postgres.sh "$bundle"
bash scripts/bash/backup-restic.sh --once
bash scripts/bash/smoke-multi-node.sh --skip-build
bash scripts/bash/smoke-android-physical.sh --serial <serial>
bash scripts/bash/smoke-android-node.sh --serial <serial> --skip-build
bash scripts/bash/package-linux.sh --profile release
bash scripts/bash/package-android.sh --profile release --abi arm64-v8a
bash scripts/bash/package-windows.sh --profile release --docker
```

Each script exits `0` on success and non-zero on failure, so it works in CI or
a pre-commit hook. On Linux without PowerShell, the bash scripts provide the
full documented toolset. `pwsh` scripts accept the same environment variables
and produce equivalent artifacts.

## Notes

- The Markdown checks ignore `target/`, `.git/`, `node_modules/`, `.cargo/`
  and editor state directories.
- `check-tests.ps1` and `check-tests.sh` run
  `cargo test --all-targets --no-default-features` and then the four UI test
  crates with `--features desktop`. They print only the summary by default; use
  `-VerboseOutput`/`--verbose` to see full `cargo test` output. Every pass
  writes its complete output to `target/gate-logs/test-core.log` or
  `target/gate-logs/test-desktop.log`, and failures print the log path and the
  complete captured output (spec 549).
- `check-whitespace.ps1`/`.sh` resolve the committed base from
  `ION_OF_NOTES_WHITESPACE_BASE`, then `origin/main`, `origin/master`,
  `upstream/main`, then `HEAD^`, and run `git diff --check` against it so
  committed trailing whitespace is caught as well as working-tree edits.
  `quality.sh` performs the same check.
- `smoke-server.ps1` runs in the Windows release assurance job; `smoke-server.sh`
  is its Linux counterpart. Use `-SkipBuild`/`--skip-build` locally to check an
  already built release binary.
- `smoke-docker` is opt-in and uses an isolated smoke volume.
- The complex multi-node and rolling migration rehearsals execute through
  `scripts/smoke_multi_node.py` and `scripts/smoke_rolling_migration.py` from
  the bash wrappers, matching the PowerShell implementations.
- No script caps Cargo jobs or disables incremental compilation; spec-048 keeps
  both at their defaults.
- `quality.ps1`/`quality.sh` run the same commands documented in `AGENTS.md`
  and `docs/testing.md`, and are used by both `.github/workflows/ci.yml` and
  `.gitlab-ci.yml`.

## Portable skill checks

Run `python .agents/skills/project-bootstrap/scripts/check_skills.py` from
the repository root. See [portable verification](../.agents/skills/project-bootstrap/references/verification.md)
for prerequisites, scope and independent evaluation scenarios.
