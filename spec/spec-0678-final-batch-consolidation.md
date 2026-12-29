# Spec 0678 — Consolidate scripts, packaging, Android and failover documentation

## Purpose and evidence

Close the follow-up batch by reconciling README and study-guide references
after scripts reorganization, client/server packaging, failover UX, physical
Android safe-area/emoji validation and Linux + Android multi-node rehearsal.

## Scope

- Update README current limitations and documentation table for packaging,
  multi-node failover/Android node rehearsal, physical Android evidence and
  remaining manual checks; remove stale “physical devices still need
  validation” claim while keeping honest pending items.
- Update the technical study guide quick file map: replace the retired E2EE
  vault entry with revisioned E2EE/MLS, add failover/Linux+Android node and
  Android layout/emoji/packaging rows.
- Record the final batch specs 0670–0678 in the ledger/index/changelog.
- Route UI endpoint parsing/remembered-session metadata through the app facade
  (`app::parse_server_endpoints`, `app::RememberedServerSession`) so the UI
  architecture boundary stays intact, and use clippy-clean range patterns for
  failover status matching.
- Run the full local quality gate (format, whitespace, clippy both feature
  sets, core + desktop/all-target tests, docs) after the batch.

## Acceptance criteria

- Documentation tests enforce current README/study-guide content and absence of
  the stale pending-physical claim.
- All batch specs are indexed; requirements/changelog/review ledger updated.
- Full gate passes; any external/unrun checks are listed explicitly.

## Test scenarios

Existing `tests/docs.rs` consolidated-doc assertions extended.

## Verification

- `cargo fmt --all --check` passed after formatting.
- `git diff --check` passed.
- `cargo clippy --offline --all-targets -- -D warnings` passed.
- `cargo clippy --offline --all-targets --no-default-features -- -D warnings`
  passed.
- `cargo test --offline --locked --all-targets --no-default-features
  --no-fail-fast` passed.
- `cargo test --offline --locked --all-targets --no-fail-fast` passed (including
  `architecture`, `docs`, `android`, `fidelity`, `remote`, `visual_matrix` and
  all other integration crates).
- Physical-only/opt-in checks run during the batch are recorded in specs
  0673–0677 (`package-linux`/`package-android`, `smoke-android-physical`,
  `smoke-android-node` via both bash and PowerShell wrappers, and emoji picker
  screenshots). Windows packaging Docker/MinGW cross-build was not executed on
  this host; the scripts and builder Dockerfile are present and documented.
