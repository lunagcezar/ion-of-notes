# Spec 578 — Desktop typed database schema and table editor

## Scope and evidence

The audit found the desktop database surface still hardcoded to the legacy
`Name/Status/Assignee/Due` rows while the v2 backend already supported typed
properties, schema editing and row pages. This spec replaces that surface with
a typed table and schema editor driven by the shared domain model.

## Acceptance and tests

- Given a page with a migrated or created inline database, when it renders,
  then columns come from the data source schema in title-first order and cells
  render according to property type (text, number, select, multi-select,
  status, date, checkbox, URL, email, phone and read-only computed/relation
  values).
- Given the schema editor, when the user adds, renames or removes a property
  (except the required title property), then the data source schema and every
  row update and persist through the workspace diff.
- Given a select/multi-select/status property, when the user adds an option
  and selects it in a cell, then the canonical option reference is stored.
- Given a row, when the user edits a cell, adds or deletes a row, then title
  and typed properties stay consistent and the edit reaches persistence via a
  full-workspace replace.
- Given a computed or linked property is unsupported, then the cell remains
  visibly read-only rather than silently discarding data.

## Plan

Add pure schema, cell and row operations on `Workspace` with integration
tests; extend the workspace diff with typed database changes; replace the
legacy desktop renderer with the typed table and schema editor using commands;
keep the legacy `TableRow` field for read compatibility only.
