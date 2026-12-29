# Spec 498 - Fourteenth-review ledger, documentation reconciliation and evidence labels

## Purpose and scope

Address R14-12 documentation/ledger requirements and consolidate the
fourteenth-review corrections into the project's documentation:
`docs/review-response.md`, study guide, testing/deployment/multi-node guides,
performance roadmap, backlog/index, spec catalog, changelog, AGENTS review
guidance and automated ledger completeness checks.

## Acceptance criteria

- `docs/review-response.md` contains a Fourteenth comprehensive review section
  with one row per finding `R14-01` through `R14-12`, each linking its
  implementing spec(s), evidence and residual risk, plus consolidated ledger
  row 14 and preserved earlier rounds.
- `tests/docs.rs` verifies all twelve R14 rows exist, reference implemented
  specs and include their expected implementing spec number.
- Documentation reflects schema v10, deriving rolling rehearsal schema/labels,
  the completed schema 6→10 rehearsal with publication-recovery scenarios,
  timeout/row-lock/worker/startup fixes, deterministic remote/subscription
  tests, scoped persistence, amplification benchmark results, publication
  identity retention ADR-026, extended skills and residual structural-write /
  Android follow-ups.
- No stale "current schema v8" or "pending benchmark/retention" claims remain
  in current documentation; historical specs retain dated status notes that
  point forward without rewriting history.
- `tests/docs.rs` link/Mermaid/table and consistency checks pass.

## Documentation updates

- `docs/review-response.md`: 14th-review finding table (R14-01..R14-12),
  follow-up paragraph, consolidated ledger row 14 and updated row 13 note.
- `docs/technical-study-guide.md`: section 17 combined-guarantee lessons
  (migration, startup snapshot, same-lease locking, post-lock time, deadlines,
  controlled interleavings, identity retention, measured persistence) with
  reading paths and exercises.
- `docs/operations/multi-node.md`: config env for identity retention, coordination
  contract (scope, startup phases, deadlines, legacy/late publication
  recovery, retention) and rewritten section 8 documenting schema 6→10
  rehearsal and passed result/commit `161390a`.
- `docs/data-model.md`: v9/v10 migrations, `ClusterWriteScope`, identity
  timestamp/retention and expected-revision locking.
- `docs/testing.md`: explicit clock/cursor/SQL-lock testing guidance, opt-in
  amplification matrix command, 14th-review rolling rehearsal result and
  updated test table entries.
- `docs/architecture.md`: schema v10 coordination contract, scoped writes and
  migration/benchmark references.
- `docs/requirements.md`, `docs/operations/deployment.md`, `docs/engineering/performance-roadmap.md`:
  NFR/status, env/deployment notes, rolling rehearsal evidence and section 14
  measured PostgreSQL amplification matrix.
- `docs/index.md`, `docs/backlog.md`, `spec/README.md`, `CHANGELOG.md` and
  `AGENTS.md`: current spec range through 498, review ledger link, current
  residual scope, fourth-teen review review guidance and benchmark command.
- `spec/spec-0474-rolling-migration-rehearsal.md`,
  `spec/spec-0481-durable-publication-identities.md` and
  `spec/spec-0496-rolling-migration-labels-and-publication-recovery.md`: dated
  status/verification notes; historical evidence preserved.

## Tests

- `tests/docs.rs` review ledger check now iterates `R14-01..=R14-12` and
  asserts each row's expected implementing spec link (485, 486, 487, 488, 489,
  490, 491, 492, 493, 494, 496, 497) and implemented status.
- Documentation cross-reference checks assert multi-node mentions the rolling
  script and cross-version evidence, deployment documents the identity
  retention env, testing documents the amplification matrix, and the specs index
  range ends at 498.

## Verification

- `cargo test --locked --no-default-features --test docs` passed after updates
  (link, table, Mermaid, spec index and review ledger checks).

## Remaining limitations

- Historical specs 475-484 are not rewritten into expanded design documents;
  the review ledger and later specs record the missing design/evidence details.
- Physical Android device/IME/accessibility verification remains external
  hardware work and is tracked as pending.
- Structural full-workspace persistence remains a documented optimization
  follow-up with benchmark data available in spec 495 / performance roadmap.
