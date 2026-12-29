# Spec 579 — Persisted typed database views in the desktop

## Scope and evidence

The backend already stored table, board, calendar and list views with filters,
sorts and grouping configuration, but the desktop only showed a hardcoded
board of three statuses and a calendar reading `Page.rows`. This spec makes the
desktop render and create persisted views over the typed data source.

## Acceptance and tests

- Given a typed data source with status/select and date properties, when the
  desktop creates a board, calendar, table or list view, then the view is
  persisted in the workspace with the matching configuration and data source.
- Given a persisted board or calendar view, when its query runs, then groups
  come from the typed property values and rows follow the view filter/sort.
- Given the rendered database, when the user selects a saved view tab, then the
  table/board/calendar/list renderer follows that view's layout and rows.
- Given an unsupported view layout (gallery/chart/form/map/dashboard), then the
  desktop does not offer creation and does not silently show a wrong layout.

## Plan

Expose `Workspace::add_database_view` with schema-derived configuration, cover
view creation/query/grouping and unsupported-layout rejection in integration
tests, and update the desktop renderer to use persisted view tabs and typed
calendar groups instead of legacy page rows.
