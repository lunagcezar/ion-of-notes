# Spec 520 - Fifteenth-review ledger, stable current open findings and schema v14 documentation

## Purpose and scope

Record and reconcile the fifteenth deep code review (R15-01 through R15-12),
remove obsolete review-round guidance, and update current documentation to
schema v14 and specs 505-523. Historical review sections and their original
verification dates remain intact.

## Acceptance criteria

- `docs/review-response.md` exposes a stable `#current-open-findings` table
  with status, verification level, evidence and residual next steps for every
  R15 finding plus physical Android checks; a dated fifteenth-review table
  links specs 505-523 and the consolidated ledger gains round 15.
- AGENTS, `docs/review-findings.md`, `docs/research/wiki-findings.md`, README and
  `docs/index.md` point to `#current-open-findings` instead of the obsolete
  twelfth-review round.
- Current guides (`AGENTS.md`, `docs/index.md`, `docs/requirements.md`,
  `docs/data-model.md`, `docs/architecture.md`, `docs/operations/deployment.md`,
  `docs/operations/multi-node.md`, `docs/testing.md`, `docs/backlog.md`,
  `docs/engineering/performance-roadmap.md`) describe schema v14, specs 505-523, benchmark
  evidence and residuals. Current operational evidence distinguishes the last
  recorded Docker rolling rehearsal (schema 6→11) from schema 12-14
  integration/migration-shape verification.
- `docs/engineering/performance-roadmap.md` records clustered request-path before/after
  (510/511), retention cleanup (512), COPY breakdown (513) and long-lived CRDT
  workloads (514).
- `spec/README.md` indexes 505-523 contiguously and docs checks pass.
- `tests/multi_node_postgres.rs` migration repair test deletes schema versions
  >=12 so it remains valid as migrations advance (schema v14).

## Implementation

Documentation, test-fixture maintenance and ledger changes only; no new
production logic beyond specs 505-519.

## Verification

`pwsh -NoProfile -File scripts/powershell/check-docs.ps1`, `cargo test --locked --test
docs`, and the final test matrix pass.

## Residual limitations

- Residual technical limitations stay visible in current open findings rather
  than being presented as complete; physical Android checks require hardware.
