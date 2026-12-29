# Spec 594 — SQLite as the default desktop workspace store

## Scope and evidence

ADR-028 deferred desktop SQLite until migration, backup, rollback and catalog
behavior were defined. This spec closes that item: a default desktop profile
now stores the active workspace and collaboration state in SQLite
(`ion-of-notes.sqlite3`), keeping the local catalog metadata and inactive
workspace snapshots in SQLite schema v6 while preserving explicit JSON-path
constructors for compatibility tests.

> **2026-12-28 follow-up (spec 598):** legacy desktop JSON profile migration
> and `.pre-sqlite.bak` backups were removed because no legacy desktop JSON
> profiles exist in use. A fresh SQLite profile is seeded directly and
> unrelated JSON files are left untouched; the historical migration clauses
> below are retained for context.

## Acceptance and tests

- Given a fresh default desktop profile, then `DesktopSession::default` and
  `build_desktop_catalog` open SQLite (not `workspace.json`), seed the
  workspace/collaboration state and expose the active catalog.
- Given legacy JSON files (`workspace.json`, `collab.json`, `workspaces.json`
  and optional `collab.history`), when SQLite is opened for the first time,
  then each file is backed up as `<filename>.pre-sqlite.bak` before migration,
  the newest durable workspace is preserved, and the original JSON files remain
  byte-for-byte unchanged.
- Given a migration or open failure, then any newly created SQLite database and
  sidecars are removed, legacy files remain untouched and `open_local` falls
  back to the explicit temporary workspace.
- Given a reopened SQLite desktop profile, then edits and catalog state survive;
  a corrupt SQLite database is preserved and opens in explicit temporary
  recovery mode without overwriting it.
- Given multiple workspaces, then SQLite schema v6 stores `desktop_catalog`
  metadata and inactive snapshots, while the active workspace stays in the
  normalized workspace tables; switching active workspace round-trips.
- Given the existing JSON desktop API (`build_desktop_at_paths`,
  `build_desktop_catalog_at_paths`, `DesktopSession::new`), then explicit JSON
  profiles remain supported and their tests stay green.

## Plan

Add SQLite schema v6 desktop catalog tables and load/save methods, compose the
default desktop through a SQLite builder with pre-migration backups and rollback
cleanup, make `DesktopCatalog` and workspace transitions use the SQLite writer
when the path ends in `.sqlite3`, expose `DesktopSession::new_sqlite`, update
docs/specs and cover migration/backup/rollback/session recovery/catalog
round-trips in tests.
