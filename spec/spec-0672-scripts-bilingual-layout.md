# Spec 0672 — Reorganize scripts by language and add missing counterparts

## Purpose and evidence

The user requested that all `.ps1` and `.sh` scripts be reorganized into
`scripts/powershell` and `scripts/bash`, exercised with both PowerShell and
bash, and completed with missing counterpart scripts in both directions.

## Scope

- Move every PowerShell script to `scripts/powershell/` and every shell script
  to `scripts/bash/`; keep shared Python engines at `scripts/`.
- Fix root-directory resolution for the new depth in every moved script.
- Add the missing bash counterparts:
  `check-docs`, `check-links`, `check-mermaid`, `check-tables`,
  `check-tests`, `check-whitespace`, `markdown-files`,
  `smoke-server`, `smoke-docker`, `smoke-external`, `smoke-multi-node`,
  `smoke-rolling-migration`, `android-spike`, `build-android`,
  `smoke-android` and `smoke-retention`.
- Add the missing PowerShell counterparts:
  `backup-postgres`, `restore-postgres`, `backup-restic`,
  `backup-restic-maintenance`, `smoke-images`, `smoke-recovery` and
  `smoke-retention`.
- Implement complex multi-node and rolling migration bash flows through shared
  Python engines (`scripts/smoke_multi_node.py`,
  `scripts/smoke_rolling_migration.py`) invoked by the bash wrappers.
- Update all repository references, workflows, docs, tests and `AGENTS.md` to
  the new paths; rewrite `scripts/README.md` for the layout and parity rules.
- `quality.sh` now calls the bash `check-tests.sh` and `check-docs.sh` helpers
  for parity with `quality.ps1`.

## Acceptance criteria

- No `.ps1` or `.sh` file remains directly under `scripts/`.
- Every script base name exists in both `scripts/powershell` and
  `scripts/bash`; the bilingual parity test enforces this.
- Bash scripts pass `bash -n`; PowerShell scripts parse cleanly and both
  documentation gates pass.
- `scripts/bash/check-tests.sh` retains logs under `target/gate-logs` and
  `check-whitespace.sh` supports `ION_OF_NOTES_WHITESPACE_BASE` and
  `--base` parity.
- CI, release workflow, docs, tests and `AGENTS.md` point at the new paths.

## Test scenarios

New `tests/docs.rs::scripts_are_grouped_by_language_with_bilingual_counterparts`;
existing docs/deployment/postgres/restic/android drift tests updated for new
paths.

## Verification

- `bash -n scripts/bash/*.sh`
- `bash scripts/bash/check-docs.sh`
- `bash scripts/bash/check-whitespace.sh`
- `pwsh -File scripts/powershell/check-docs.ps1`
- `pwsh -File scripts/powershell/check-whitespace.ps1`
- `cargo test --offline --test docs`
