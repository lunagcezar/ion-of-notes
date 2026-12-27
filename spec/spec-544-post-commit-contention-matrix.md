# Spec 544 - Real PostgreSQL post-commit contention matrix

## Purpose and scope

Address R17-01 through R17-03 verification recommendations from the
seventeenth deep code review. Combine delayed post-commit validation,
independent row locks, bounded cleanup and natural TTL takeover against a real
PostgreSQL adapter to prove the ownership lifecycle end to end.

## Acceptance criteria

- The real PostgreSQL contention matrix verifies that an expired post-commit
  renewal validation does not return a usable lease even when its cleanup is
  blocked by an independent row lock.
- The blocked validation completes within the bounded cleanup budget rather
  than waiting for the external lock release; deferred cleanup metrics remain
  observable.
- When deferred cleanup could not clear the row, the expired ownership is
  unusable by authoritative database time and a newer worker owner can take
  over with a new generation and reset renewal identity.
- Together with specs 540-543 coverage, the matrix exercises older renewal vs
  newer renewal, worker cleanup contention, workspace acquisition cleanup
  contention/deferred recovery, equal expiration/reassignment and TTL fallback.
- Regression
  `tests/multi_node_postgres.rs::postgres_post_commit_contention_matrix_verifies_bounded_cleanup_and_ttl_fallback`.

## Design

Test-only real-PostgreSQL matrix using `DatabaseRowLock`, the diagnostic
post-commit validation delay and public coordinator metrics/interfaces.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

This matrix uses a row lock as contention rather than an OS-level network
partition; TTL remains the final recovery safeguard when deferred cleanup is
not invoked.
