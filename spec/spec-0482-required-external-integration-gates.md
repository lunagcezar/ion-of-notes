# Spec 482 - Required external integration gates and shared failure tests

## Purpose and scope
Optional PostgreSQL/Redis tests report an explicit skip when unconfigured, and fail closed when required by the matching REQUIRE environment variable.

## Acceptance criteria
- CI adapter and external smoke jobs set `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1` and `ION_OF_NOTES_REQUIRE_REDIS_TESTS=1`.
- A configured gate cannot silently pass without executing assertions.
- `tests/common/mod.rs` resolver used by all opt-in adapter tests; deployment test guards CI/smoke flags.

## Test scenarios
- Required-gate helper, environment wiring and failure-interleaving PostgreSQL regressions implemented.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
