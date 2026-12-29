# Spec 548 - Separate deadline rejection, completion and cleanup tests

## Purpose and scope

Address R17-05 from the seventeenth deep code review. Deadline tests accepted
up to 7.5x caller timeout (120 ms timeout with a 900 ms allowed elapsed time),
conflating late-ownership rejection, cleanup correctness and contended cleanup
latency. Separate properties and tighten elapsed assertions around the
documented validation delay plus bounded cleanup budget.

## Acceptance criteria

- A dedicated regression
  `tests/multi_node_postgres.rs::postgres_deadline_rejection_cleanup_and_contention_are_separately_observable`
  independently establishes:
  - late ownership is rejected (`TimedOut`, no lease returned);
  - when cleanup is uncontended it clears the exact ownership row and records
    a cleared outcome (not deferred);
  - under row contention the same rejection completes within the diagnostic
    delay plus bounded cleanup budget, records deferred/failure metrics and
    leaves the locked row rather than blocking indefinitely.
- Existing combined post-commit validation tests use computed bounds
  (`delay + OWNERSHIP_CLEANUP_LOCK/STATEMENT_TIMEOUT + scheduling margin`)
  instead of a 900 ms/1500 ms blanket allowance.
- Tests still use explicit row locks and database-state inspection for
  ordering, with the diagnostic sleep only measuring simulated validation
  latency.

## Design

Test-only changes in `tests/multi_node_postgres.rs`; production behavior from
specs 542-543.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

Elapsed-time assertions include a small scheduling margin for debug-profile
CI hosts; database lock inspection remains the primary contention evidence.
