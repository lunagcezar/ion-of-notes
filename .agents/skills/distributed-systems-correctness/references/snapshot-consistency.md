# Snapshot and discontinuity consistency checklist

- Load mutually dependent workspace/collaboration state from one repeatable-read
  snapshot established after any initialization lock wait.
- Revision-aware projection reuse: cheaply read authoritative versions plus
  change markers (including row identity for versionless collaboration edits);
  reuse only when cache, local state and authoritative markers all match.
- Load the snapshot and its revision markers in the same repeatable-read
  transaction (PostgreSQL) or read transaction (SQLite); successful fenced
  writes return the committed revisions from the write transaction. Never pair
  an older loaded snapshot with a newer marker query.
- Advance an authoritative collaboration generation for every persistent
  collaboration mutation, including sharing/invitation/profile/outbox changes
  that leave domain fields logically identical; reject same-version divergent
  metadata in the transactional fence. Check that a stale node's unrelated
  write preserves the peer mutation.
- Candidate-state mutation: change a clone, persist, then install only after
  success. On rejection or uncertain outcome invalidate the cached projection
  and require a fresh coherent load; fail closed with 503 if recovery is
  unavailable. Test failure -> read -> unrelated write -> fresh node restart
  for membership, sharing, account, comment, workspace and CRDT paths.
- Bound on-publish retention cleanup to a small batch; run maintenance cleanup
  in independently committed batches with explicit row, workspace, batch and
  elapsed-time budgets, deterministic paged eligible-workspace discovery and a
  resumable cursor, and protect pending identities. Never materialize every
  workspace before applying the budget.
- Any mismatch reloads one complete coherent snapshot; explicit resets force
  reload. Test repeated same-node reads/writes add zero snapshot loads and a
  second node reloads once then reuses, including share revocation freshness.
- Test event cursors both before retained history and ahead of the latest
  authoritative sequence; both must produce explicit reset semantics and
  subscription recovery/resume.
- Propagate initialization lookup failures instead of silently starting at 0.
