# Spec 294 — History migration and rollback regressions

## Purpose

Extend the fifth review's regression coverage to legacy SQLite collaboration
JSON and joint workspace/collaboration transactions.

## Acceptance criteria

- Given inline legacy history, when a write changes an existing revision
  identity's content, then it fails and reopening still returns the legacy
  snapshot. A subsequent identical save can migrate it.
- Given a joint workspace and collaboration write that prunes and appends
  versions before finding a conflict, when the write fails, then reopening
  restores the complete previously committed workspace and history.

## Tests and plan

1. Extend the existing legacy SQLite fixture with a conflicting migration.
2. Test rollback through the public atomic snapshot port and reopen the file.
3. Validate the inline history inside the existing write transaction before
   replacing metadata or normalizing history.

Both regressions use real SQLite files and reopen them. There is no new binary
entry point and no visual surface.

The legacy migration regression accepted the conflicting revision before the
fix. Both regressions and the default suite passed after the fix.
