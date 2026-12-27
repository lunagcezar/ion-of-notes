# Lease interleaving checklist

- Hold a row lock (SELECT ... FOR UPDATE) to delay ownership lookup; verify
  expiry uses database time read after the lock.
- Hold a table SHARE lock to let SELECT/FOR UPDATE run while delaying
  INSERT/UPDATE; verify expiry is computed at SQL execution time, not before.
- Make a lock wait exceed the caller deadline; assert TimedOut within budget,
  no partial ownership row, and no token left active.
- Assert a successful acquisition/claim is immediately active and can authorize
  a fenced mutation or commit before returning.
- Test released rows stay released and active rows/tokens stay untouched after
  timed-out contenders.
- Test renewal blocked after ownership validation: expiry during the UPDATE
  wait must reject renewal rather than revive ownership.
- Test same-node release/reacquisition yields distinct tokens and old
  generations/tokens cannot mutate a newer period.
- Treat the post-commit authoritative time read as part of the caller's
  deadline: run it in a transaction with the remaining budget as lock/statement
  timeouts, recheck elapsed time after the read and commit, and clean up the
  ownership row on timeout, error or expiry before returning. Apply the same
  rule to worker claim/renew with a deterministic delayed-validation test that
  asserts elapsed time and durable cleanup.
- Track worker renewal operation identity within a generation (schema v15
  `renewal_revision`). Match job, owner, generation and revision in cleanup and
  release; prove an older timed-out renewal cannot clear a newer successful
  renewal and that equal-expiry renewals and reassignment preserve ownership.
- Give compensation its own bounded budget (50 ms pool checkout, 10 ms lock,
  25 ms statement), classify `CleanupOutcome`, preserve the primary error and
  count metrics. On uncertain workspace cleanup, verify the exact token is
  queued in the bounded deferred queue, retried, recovered, and audited while
  TTL provides the final fallback.
- Split deadline assertions: late ownership rejection, timely completion and
  contended cleanup are separate properties with bounds computed from the
  diagnostic delay plus the cleanup budget; do not use one blanket maximum.
- Discover maintenance workspaces through deterministic keyset pages and
  apply independent row, workspace, batch and deadline budgets. Prove fresh and
  pending-protected populations are not scanned, progress resumes from the
  returned cursor without skipping work, and contention stops cleanly before
  resuming.
