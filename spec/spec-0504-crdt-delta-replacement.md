# Spec 504 - CRDT authoritative replacement delta encoding and corrected benchmark fixture

## Purpose and scope

Close the CRDT generation-encoding follow-up in two parts:

1. The CRDT benchmark fixture passed `pages * blocks_per_page` to
   `workspace_fixture`, whose second argument is blocks *per page*. The
   `crdt_100_pages` scenario therefore actually measured 100 pages x 5,000
   blocks (500,000 blocks), not 100 pages x 50 blocks (5,000 blocks), and
   reported 403 MB encoded state instead of ~3.9 MB.
2. Authoritative REST replacements rebuild one CRDT generation document for
   stale-client convergence. `replace_page_snapshot` previously removed and
   reinserted every title/block text, every structure map entry, every property
   and every row register even when unchanged, so every REST edit re-encoded the
   entire page history and repeated replacements grew state without bound.

## Acceptance criteria

- Given repeated authoritative page replacements that change only title and
  one block text on a 100-block page, full CRDT state length growth stays
  bounded (less than 8 KiB over four replacements) instead of re-encoding all
  100 blocks; stale clients applying incremental generation updates converge to
  each new title/body.
  - Red: `tests/crdt.rs::repeated_authoritative_replacements_do_not_reencode_unchanged_page_content`
    failed with lengths `[66456, 68882, 71299, 73715, 75930]` (growth 9,474 B).
  - Green: the test passes after delta replacement.
- Returning clients converge when an authoritative replacement removes a
  block, adds a block, edits text/title and adds a property:
  `authoritative_replacement_converges_changed_structure_properties_and_text`.
- `replace_page_snapshot` only removes absent keys, inserts changed/new map
  entries and skips equal title/text/structure/property/row values; changed
  text still uses remove+insert under the fresh generation client id, and a
  generation id still includes canonical old-document history (spec 451).
- The CRDT matrix uses `workspace_fixture(pages, blocks_per_page)` and asserts
  exactly `pages * blocks_per_page` blocks exist.
- Benchmark numbers in specs 500/502 and `docs/engineering/performance-roadmap.md` are
  corrected to the true measured scenario sizes; corrected matrix and
  generation reconstruction results are recorded below.
- Existing CRDT, UI CRDT, cluster, and full test suites pass.

## Implementation

- `src/server/crdt.rs::replace_page_snapshot`:
  - reads current title, block text, structure, property and row maps;
  - builds desired sorted maps (`collect_structure_entries`,
    `desired_row_entries`);
  - only mutates entries whose current value differs or that are absent;
  - skips title/text replacement when equal.
- `tests/crdt.rs`: red/green delta-encoding regression and structural/property
  replacement convergence regression.
- `tests/postgres_perf.rs`: fixture argument fix + exact block count assertion
  for the CRDT matrix.

## Verification evidence

Debug-profile Windows/PostgreSQL 16, 2026-12-22:

| CRDT matrix scenario | Documents | Encoded bytes | Encode all | Decode all | Hydrate all | Hydrate one |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 pages x 10 blocks | 10 | 76,960 | 0.25 ms / 168,380 B | 1.68 ms / 251,352 B | 2.45 ms / 237,824 B | 1.37 ms / 17,461 B |
| 100 pages x 50 blocks | 100 | 3,917,185 | 14.12 ms / 13,216,690 B | 102.66 ms / 11,236,100 B | 13.60 ms / 14,742,112 B | 1.82 ms / 163,293 B |
| 1 page x 5,000 blocks | 1 | 4,001,707 | 10.62 ms / 8,468,902 B | 95.90 ms / 11,840,272 B | 28.25 ms / 12,383,997 B | 13.68 ms / 12,383,680 B |

Generation reconstruction (`ION_OF_NOTES_PERF=1 cargo test --locked
--no-default-features --test perf perf_crdt_generation_reconstruction_matrix`):

| Operation | Before | After |
| --- | ---: | ---: |
| Small page | 11.4 ms / 181,710 B | 4.4 ms / 158,531 B |
| 5,000-block page | 1,041.2 ms / 93,001,693 B | 944.4 ms / 78,483,744 B |
| 1,000-row database page | 76.3 ms / 9,276,057 B | 71.8 ms / 8,035,209 B |
| 100 initialized documents | 125.4 ms / 9,334,982 B | 113.7 ms / 8,305,632 B |
| Reset recovery (100 documents) | 124.1 ms / 9,341,442 B | 114.1 ms / 8,074,902 B |
| Repeated replacements p50 / alloc growth | 6.5 ms / 362,811 -> 501,267 B | 4.0 ms / 310,274 -> 317,970 B |

## Remaining limitations

- Rebuilding a generation document still copies the old Yrs state through
  encode/decode; the 5,000-block single replacement remains ~0.9 s / 78 MB in
  debug, though repeated replacements no longer grow with unchanged page
  content.
- Generation history preserves old operations for stale-client convergence;
  history compaction/GC would require a client resync protocol decision.
- Physical Android device/IME/accessibility checks remain out of scope.
