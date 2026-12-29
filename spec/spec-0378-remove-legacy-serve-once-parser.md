# Spec 378 - Remove the legacy serve_once HTTP/1.1 parser

Retire the hand-written loopback HTTP parser and `serve_once` path once every
remaining caller/test uses the Axum adapter/contract suite. Keep required
server behavior and test coverage intact while deleting duplicate protocol
code.

## Purpose and scope

- Identify every caller of `serve_once`, `src/server/http.rs` parser/format
  functions and tests using them (server tests, smoke scripts, library API
  consumers, docs references).
- Port remaining tests to the Axum contract suite or a smaller test-only helper
  built on the real router; remove `serve_once`/manual parser code that no
  longer has a production customer (or move a minimal parser helper into test
  support if a test genuinely needs it, documented).
- Keep the public `WorkspaceApi`/`WorkspaceServer` behavior, loopback usage and
  `--serve` Axum path unchanged; update public exports if removing legacy types.
- Update `docs/architecture.md`, `docs/engineering/refactoring-roadmap.md`,
  `docs/api-contract.md` and any comments that reference the legacy parser.
- Out of scope: changing Axum routes, TLS/reverse-proxy behavior, multi-node,
  new HTTP features.

## Evidence

- `docs/engineering/refactoring-roadmap.md` §2 defers: "`server/http.rs` remains a
  hand-written HTTP/1.1 parser used by tests and `serve_once`. Keep it as an
  explicit compatibility adapter or move it under test support after checking
  every caller."
- `src/server/http.rs` implements parse/format/serve_once; `src/server/web/`
  is the Axum adapter; `tests/server.rs`/`tests/web.rs`/`tests/contract.rs` and
  docs (`architecture.md`, `docs/api-contract.md`) may reference the legacy
  path.
- CLI contract in `src/cli.rs`/`src/app.rs`/`main.rs` handles `--serve`.

## Acceptance criteria

- Given the repository after the change, when searching for `serve_once` and
  the hand-written parser entry points, then there are no production callers or
  dead duplicated parser/format code left; any remaining helper is confined to
  test support and documented.
- Given all existing HTTP/server contract behaviors (status/envelopes/auth/
  headers/timeouts), when the migrated test suites run through Axum, then
  coverage is preserved or improved with no skipped behavior.
- Given `cargo test` default and core features, then server/web/contract tests
  pass; `--serve` still starts the Axum server and passes smoke checks.
- Given the public library API, then removed types/functions are not needed by
  documented consumers or examples; any breaking removal is documented in the
  spec/changelog (project not published to crates.io).
- Given architecture docs/roadmap, then the deferred entry is marked completed
  and `server/http.rs` is gone or reduced to its documented purpose.

## Test scenarios (written before implementation)

1. Inventory/compile check: grep for `serve_once`/legacy parser usages; move
   tests to `tests/web.rs`/`tests/contract.rs` with equivalent assertions.
2. Run server/contract/web/smoke suites; verify CLI `--serve` smoke still works.
3. `tests/architecture.rs` guard: no production module uses a manual HTTP
   parser; server tests exercise the real Axum router.
4. Documentation checks: no stale references to `serve_once`.

## Design

- Prefer deleting the legacy parser entirely after migrating tests; if a
  specific test needs low-level parser edge cases, keep a test-only harness.
- Use existing `tower::ServiceExt`/Axum router tests rather than binding
  listeners where possible; keep listener smoke opt-in/deterministic.
- Do not change the CLI flags or route behavior.

## Plan

- [ ] Inventory callers and mark each test/helper for migration.
- [ ] Move/port tests to the Axum contract suite; verify coverage.
- [ ] Delete legacy parser/`serve_once` and unused exports.
- [ ] Update docs/architecture/roadmap and run full server/web tests.

## Verification

- No production `serve_once`/manual parser remains; migrated contract tests
  pass; `--serve` smoke succeeds; docs have no stale references.
