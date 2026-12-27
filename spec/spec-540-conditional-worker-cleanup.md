# Spec 540 - Conditional worker cleanup preserving newer renewals

## Purpose and scope

Address R17-01 from the seventeenth deep code review. Compensation for a
failed post-commit worker validation must identify the exact operation being
compensated and must not mutate a newer successful renewal or a newer
ownership generation.

## Acceptance criteria

- Worker delayed cleanup updates a row only when job, owner, generation and
  renewal revision all match the failed operation's lease.
- An earlier renewal whose post-commit validation times out cannot clear a
  newer successful renewal committed in the same ownership generation.
- The newer renewal remains durable and active according to database time and
  can be released only with its exact lease representation.
- Regression
  `tests/multi_node_postgres.rs::postgres_older_renewal_timeout_cannot_clear_newer_successful_renewal`
  commits renewal revision 1, delays its validation past the deadline, commits
  renewal revision 2, lets revision 1 fail and verifies revision 2 remains
  active until exact release.

## Design

`clear_delayed_claim` in `src/cluster/postgres/workers.rs` uses the full
operation identity (`job_id`, `owner`, `generation`, `renewal_revision`) in its
UPDATE predicate. The newer renewal advances the revision inside its UPDATE
transaction before commit, so earlier compensation matches zero rows.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

Bounded cleanup execution and uncertain workspace cleanup are addressed by
specs 542-543.
