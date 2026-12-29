# Spec 561 - SQLite page-marker projection deltas

## Purpose and scope

Close the documented adapter fallback where SQLite returned no page markers
and therefore reloaded the complete coherent workspace snapshot after any peer
revision change. PostgreSQL already implemented page markers and incremental
projection deltas (spec 559); SQLite now provides the same contract.

## Acceptance criteria

- Given a persisted SQLite workspace and collaboration snapshot, when
  `SqliteStore::load_cluster_projection` returns a projection, then it includes
  a content marker for every ordered page derived from page metadata, position
  and sorted block rows.
- Given a cached SQLite projection and its revisions/markers, when one page is
  edited and persisted, then `SqliteStore::load_cluster_projection_delta` returns
  only the metadata head, page order, changed page with its block tree, the new
  marker and changed collaboration when its marker changed.
- Given the merged markers from that delta, a repeated delta request returns no
  changed or removed pages and no collaboration payload.
- Given a page removed from a full SQLite snapshot, the next delta reports its
  id in `removed_pages` and does not re-send unchanged pages.
- `SqliteStore` returns `None` for missing workspace/collaboration state or
  inconsistent page rows so the server falls back to the coherent snapshot.
- Adapters that opt out of markers keep the trait default `None` fallback; the
  deterministic test harness `SharedStore` continues exercising that fallback.

## Test scenarios

- Red: `tests/sqlite_store.rs::sqlite_projection_delta_loads_only_changed_and_removed_pages`
  failed because `page_markers` was empty (`0` vs `5`).
- Green: the same test passes with non-empty markers, single changed page,
  no-op merged delta and removed page reporting.

## Implementation

- `src/store/sqlite.rs`: transaction-local `read_sqlite_page_markers` hashes
  page/block content; selective `read_sqlite_pages_by_ids` reads only changed
  pages; `cluster_projection` returns markers; inherent and trait
  `load_cluster_projection_delta` implement the delta contract.
- `tests/sqlite_store.rs`: SQLite delta regression analogous to the PostgreSQL
  delta test.

## Verification

`cargo test --locked --no-default-features --test sqlite_store
sqlite_projection_delta_loads_only_changed_and_removed_pages -- --exact
--nocapture` passed after the implementation and failed at the marker assertion
before it.

## Residual limitations

Markers are computed from the local page/block rows inside the SQLite read
transaction; this avoids a schema migration for a marker table. Future adapters
that do not implement page markers still receive the coherent snapshot
fallback.
