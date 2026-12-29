# Scripts

Small PowerShell checks used by contributors and agents. They are safe to run
from the repository root and do not modify files.

| Script | Purpose |
| ------ | ------- |
| `check-links.ps1` | Every relative Markdown link resolves to an existing file. |
| `check-mermaid.ps1` | Every Mermaid fence is closed and starts with a recognized diagram type. |
| `check-tables.ps1` | Every Markdown table has a consistent number of columns. |
| `check-docs.ps1` | Runs the three documentation checks above. |
| `check-tests.ps1` | Runs the core tests without the desktop stack, then the desktop UI tests, retains full logs under `target/gate-logs/` and prints the combined total. |
| `check-whitespace.ps1` | Fails on trailing whitespace or leftover conflict markers in changes since the merge base (or `ION_OF_NOTES_WHITESPACE_BASE`). |
| `quality.ps1` | Full gate: `cargo fmt --check`, committed-range whitespace, clippy, core + desktop tests with retained logs and documentation checks. |
| `smoke-server.ps1` | Builds/runs the headless server with a temporary SQLite database and authenticates, checks health and the API, and reads the page after restarting with the same database. |
| `smoke-docker.ps1` | Opt-in Compose smoke: build, health, page write/read and volume persistence across recreate. |
| `smoke-backup-restore.ps1` / `.sh` | Opt-in Docker backup/restore rehearsal: server data, consistent backup, fresh-volume restore, history/credential/edit persistence and corrupt-backup rejection. |
| `backup-restic.sh` | External online bundle + Restic/SFTP backup job (one-shot or loop); see `docs/operations/deployment.md`. |
| `backup-restic-maintenance.sh` | Admin-only Restic integrity check and retention/prune with separate credentials. |
| `backup-postgres.sh` | Verified PostgreSQL `pg_dump` + optional shared-content bundle with manifest/`COMMITTED`. |
| `restore-postgres.sh` | Verify and restore a PostgreSQL multi-node bundle into fresh targets. |

## Usage

From the repository root:

```powershell
pwsh -File scripts/quality.ps1
pwsh -File scripts/check-docs.ps1
pwsh -File scripts/check-tests.ps1
pwsh -File scripts/check-tests.ps1 -VerboseOutput
pwsh -File scripts/smoke-server.ps1
pwsh -File scripts/smoke-docker.ps1
pwsh -File scripts/smoke-backup-restore.ps1
bash scripts/smoke-backup-restore.sh ion-of-notes-server:local --skip-build
```

Each script exits `0` on success and non-zero on failure, so it works in CI or
a pre-commit hook.

## Notes

- The Markdown checks ignore `target/`, `.git/` and `node_modules/`.
- `check-tests.ps1` runs `cargo test --all-targets --no-default-features`
  and then the four UI test crates with `--features desktop`. It prints only
  the summary by default; use `-VerboseOutput` to see the full `cargo test`
  output. Every pass writes its complete output to
  `target/gate-logs/test-core.log` or `target/gate-logs/test-desktop.log`, and
  failures print the log path and the complete captured output (spec 549).
- `check-whitespace.ps1` resolves the committed base from
  `ION_OF_NOTES_WHITESPACE_BASE`, then `origin/main`, `origin/master`,
  `upstream/main`, then `HEAD^`, and runs `git diff --check` against it so
  committed trailing whitespace is caught as well as working-tree edits.
  `quality.sh` performs the same check.
- `smoke-server.ps1` runs once in the Windows release assurance job. Use
  `-SkipBuild` locally to check an already built release binary.
- `smoke-docker.ps1` is opt-in and uses an isolated smoke volume.
- No script caps Cargo jobs or disables incremental compilation; spec-048 keeps
  both at their defaults.
- `quality.ps1` runs the same commands documented in `AGENTS.md` and
  `docs/testing.md`, and is used by both `.github/workflows/ci.yml` and
  `.gitlab-ci.yml`.

## Portable skill checks

Run `python .agents/skills/project-bootstrap/scripts/check_skills.py` from
the repository root. See [portable verification](../.agents/skills/project-bootstrap/references/verification.md)
for prerequisites, scope and independent evaluation scenarios.
