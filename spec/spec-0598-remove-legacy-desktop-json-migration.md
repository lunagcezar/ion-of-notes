# Spec 598 — Remove legacy desktop JSON profile migration

## Scope and evidence

The SQLite desktop default from spec 594 included a one-time importer for
legacy `workspace.json`/`collab.json`/`workspaces.json` profiles. The product
has no legacy desktop JSON profiles to preserve, so the importer, backup files
and migration-specific public builder arguments are unnecessary complexity.
Fresh SQLite profiles are seeded directly and explicit JSON-path constructors
remain for compatibility and tests.

## Acceptance and tests

- Given a fresh desktop profile path, when `build_desktop_catalog_sqlite_at`
  runs, then it opens/creates `ion-of-notes.sqlite3`, seeds SQLite directly and
  exposes the active catalog without reading or modifying unrelated JSON files.
- Given an edit followed by reopen, then SQLite persistence round-trips the
  workspace/catalog state and the unrelated JSON file stays byte-identical.
- Given an existing corrupt database or a directory at the database path, then
  opening fails without deleting or overwriting the pre-existing path; a newly
  created database is removed only when initialization fails.
- Given existing explicit JSON desktop constructors, then they keep working for
  compatibility and tests.
- Given documentation, then desktop persistence docs and the technical study
  guide no longer claim automatic legacy JSON migration or `.pre-sqlite.bak`
  backups.

## Plan

Remove the migration/backup helper and legacy arguments from `src/app.rs`,
simplify the SQLite desktop session wiring, replace the migration test with a
fresh-profile/ignore-JSON regression test, and update requirements, ADR-028,
spec 594 with a dated follow-up note, persistence/data-model/README/study
guide documentation and the spec catalog.
