# Spec 577 — Typed database model and legacy migration

## Scope and evidence

The v2 backend models databases, data sources, typed properties, rows and
views, and `Workspace::ensure_data_sources` already converts legacy
`TableRow` pages. The desktop still had no direct lookup from a page to its
inline database/data source, so the UI could not consume the typed model and
remained on fixed `Name/Status/Assignee/Due` columns.

## Acceptance and tests

- Given a page with legacy inline table rows, when the workspace is
  normalized, then a typed database with one data source exists under that
  page and every legacy row becomes a row page with typed property values.
- Given the normalized workspace, when it is serialized and reopened, then the
  database, data source, property values and row ids survive unchanged.
- Given a page id, when the typed database or active data source is requested,
  then trashed databases/data sources are ignored and the owning page is
  resolved without relying on legacy table fields.
- Given normalization runs repeatedly, then it is idempotent.

## Plan

Expose page-to-database and page-to-data-source lookup helpers on `Workspace`
and cover migration, round-trip and idempotency in the properties integration
tests. The desktop renderer migration to these helpers lands with the schema
editor in the following cycle.
