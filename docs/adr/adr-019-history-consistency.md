# ADR-019 — Consistent collaboration history snapshots

Status — Proposed after the fifth review on 2026-12-17

The collaboration store accepts complete snapshots. SQLite separates version
bodies from metadata and skips existing page/version pairs. An isolated test
at eca37fc observed a successful save returning stale history after reopen.

For immutable revisions, accept identical retries and reject conflicting
content atomically. Document that rule on the port before implementation.
If replacement is required, provide an explicit atomic replacement operation.
Read metadata and version rows in one SQLite read transaction, including the
legacy JSON fallback. Preserve the incremental write advantage and measure
the cost of identity checks before choosing a representation.

Test identical retries, conflicting bodies with unchanged titles, metadata
changes, pruning, migration, transaction rollback and concurrent reopen.
The existing append workload should retain stable row IDs.
