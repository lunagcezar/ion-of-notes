# Spec 291 — Immutable SQLite history

## Purpose

Preserve the identity of a retained SQLite page revision across acknowledged
writes. Evidence comes from the fifth review's public store reproduction at
`eca37fc`. This change has no visual surface.

## Acceptance criteria

- Given a durable revision, when a snapshot includes an identical revision,
  then the save succeeds and the existing row keeps its identity.
- Given a durable revision, when its title, actor, timestamp or page body
  differs under the same page/version key, then the write reports the key and
  leaves the durable snapshot unchanged.
- Given a snapshot containing duplicate revision keys, when it is submitted,
  then it is rejected as ambiguous.

## Tests and plan

1. Reopen after an identical retry and after each conflicting write through the
   public store API. Check forward appends and retention with the existing
   SQLite integration test.
2. Compare incoming revisions inside the existing write transaction and keep
   matching rows untouched.
3. Run the integration and default suites and update the changelog.

The integration tests reopen real SQLite files in isolated temporary paths.
No new cross-process entry point is introduced, so no binary smoke test is
needed.
