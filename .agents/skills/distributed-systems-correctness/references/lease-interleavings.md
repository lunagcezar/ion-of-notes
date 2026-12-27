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
