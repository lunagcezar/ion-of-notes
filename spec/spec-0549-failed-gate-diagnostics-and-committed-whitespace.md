# Spec 549 - Retain failed-gate diagnostics and check committed whitespace

## Purpose and scope

Address R17-06 from the seventeenth deep code review. One initial default-suite
failure lacked retained diagnostics, and the committed range contained trailing
whitespace in `tests/multi_node_postgres.rs` because `git diff --check`
without a base only inspected the working tree. Retain complete test-gate
logs, surface them on failure, and enforce whitespace checks over the
committed range in both local gates and the portable docs test.

## Acceptance criteria

- Remove the trailing whitespace in the committed `tests/multi_node_postgres.rs`
  publication-budget query (the old line 4032).
- `scripts/powershell/check-tests.ps1` always writes each pass's complete output to
  `target/gate-logs/test-core.log` and `target/gate-logs/test-desktop.log`,
  captures output even when a native command emits stderr, prints the log path
  and complete output on failure, and exits non-zero with the cargo exit code.
- `scripts/powershell/check-whitespace.ps1` resolves a committed base from
  `ION_OF_NOTES_WHITESPACE_BASE`, `origin/main`, `origin/master`,
  `upstream/main`, or `HEAD^`, runs `git diff --check` against it (catching
  trailing whitespace and leftover conflict markers across committed and
  uncommitted tracked changes), and prints diagnostics on failure.
- `scripts/powershell/quality.ps1`, `scripts/bash/quality.sh`, and the GitHub CI check job run
  the committed-range whitespace check; `scripts/README.md`, `docs/testing.md`
  and `docs/contributor-guide.md` document the logs and check.
- `tests/docs.rs` asserts the scripts retain diagnostics and enforce the
  whitespace check, and runs `git diff --check` over the merge-base range when
  `origin/main` is available.

## Design

`scripts/powershell/check-tests.ps1` temporarily sets `$ErrorActionPreference = Continue`
around the native cargo invocation, writes the captured output to the gate-log
directory regardless of outcome, and reports the log path on failure.
`scripts/powershell/check-whitespace.ps1` mirrors the shell logic added to
`scripts/bash/quality.sh`.

## Verification

`pwsh -File scripts/powershell/check-whitespace.ps1`, `cargo test --test docs`, and the
full quality gate.
