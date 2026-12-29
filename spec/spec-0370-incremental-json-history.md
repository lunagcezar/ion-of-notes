# Spec 370 - Incremental JSON history persistence

Stop rewriting/encoding the complete collaboration history on every JSON
adapter save. Decide and implement an incremental JSON persistence format (or
an explicit documented dev-only decision if JSON is not expected to scale),
preserving atomic writes, migration and corruption safety.

## Purpose and scope

- Measure the current JSON adapter save cost at increasing history sizes using
  the opt-in history benchmark, then implement an incremental representation
  for page history (for example per-page version files/segments or an append-
  only log with periodic compaction) that writes only new versions.
- Keep `CollabStore` external behavior identical: same version ordering,
  50-version retention/prune, identical retry/conflict rules, explicit encoding
  errors, loadability after restart and JSON migration compatibility.
- Preserve atomicity and failure safety: temporary file/segment + rename or
  equivalent; failed save must leave the previous complete history readable
  and must not seed/overwrite corrupt history.
- Migrate existing `collab.json` (with inline versions) on first load/save
  without data loss; document/compatibility state format version.
- Update benchmark/results in `docs/engineering/performance-roadmap.md` with before/after
  numbers.
- Out of scope: replacing JSON with SQLite/PostgreSQL, multi-process writers on
  the JSON adapter, changing retention limits.

## Evidence

- `docs/engineering/performance-roadmap.md` §6–7: "The JSON adapter still serializes the
  full history document"; "Incremental JSON history: SQLite now stores versions
  in rows (spec 286); the JSON adapter still writes the full history document."
- `src/store`/`src/collab.rs` persist collaboration JSON; spec 269 deferred
  history encoding and spec 297 compares JSON/SQLite save behavior.
- `tests/collab_store.rs`/`tests/store.rs` cover JSON round trips, corrupt-file
  behavior and atomic writes (specs 019/139).

## Acceptance criteria

- Given a collaboration state with N retained versions and one new version,
  when the JSON adapter saves, then the write cost/bytes do not grow with the
  full encoded history (only new revision/meta is written; compaction may be
  amortized/documented), confirmed by benchmark numbers.
- Given the resulting files, when a new store instance loads, then all
  workspace/collab metadata and version snapshots (order, actor, encoded body)
  are identical to the previous full-document round trip.
- Given legacy `collab.json` containing inline versions, when opened by the new
  implementation, then it loads without loss and migrates on the next safe
  save; a failed migration leaves the original readable.
- Given an identical retry after a successful save, then no duplicate revision
  is created; given a conflicting revision key, then it is reported per the
  shared history contract (ADR-019) and no partial history is left.
- Given a crash/failure during write (simulated temp/rename failure), then the
  previous complete state loads and no truncated JSON is accepted as valid.
- Given corruption of a history segment/root, then loading returns an explicit
  error rather than silently seeding/overwriting; tests enforce this.
- Given retention exceeds 50 versions, then pruning removes old data from the
  incremental storage as well (no unbounded orphan growth).
- Given benchmark docs, before/after numbers and the chosen JSON format
  decision are recorded.

## Test scenarios (written before implementation)

1. `tests/collab_store.rs`/`tests/store.rs`: round trip with multiple pages/
   versions, legacy migration, retry/conflict, prune, failure injection/atomic
   rename, corrupt segment error.
2. Shared history contract suite (spec 293) extended to JSON incremental
   semantics.
3. `tests/perf.rs` or history benchmark: save bytes/time with N versions
   proving incremental write; record in performance roadmap.
4. Restart/reopen test and file-format version documentation check.

## Design

- Prefer a layout under the data directory (e.g., collaboration metadata JSON +
  per-page append/segment files and a manifest) with documented format version;
  keep one small self-contained store module and no new heavy dependency
  (serde_json + standard file ops).
- Keep `CollabStore` port and model serialization stable; migration reads old
  inline versions and writes the new layout atomically. If the benchmark shows
  JSON is intentionally dev-only for large histories, document that decision
  explicitly instead of changing format—but still cover the measured evidence.
- Update `docs/security/persistence-integrity.md`, `docs/engineering/performance-roadmap.md`.

## Plan

- [ ] Write failing migration/round-trip/failure/incrementality tests and a
  baseline history benchmark.
- [ ] Implement the incremental JSON layout, migration and prune.
- [ ] Re-run benchmark, record results in performance roadmap, update docs.
- [ ] Run store/collab/persistence and opt-in perf tests.

## Verification

- Contract tests pass for legacy/new/corrupt/failed saves; benchmark shows
  save no longer encodes full history; documentation and data-model notes
  describe the format and migration.
