# Spec 514 - CRDT long-lived workload measurements

## Purpose and scope

Address the measurement direction of R15-08 from the fifteenth deep code
review. Delta replacement (spec 504) removed re-encoding of unchanged page
content, but full generation reconstruction still copies old Yrs state. Before
introducing a history-compaction protocol, measure long-lived documents,
multiple clients, nested blocks, property maps, returning clients and deleted
history.

## Acceptance criteria

- Opt-in `tests/perf.rs::perf_crdt_long_lived_workload_matrix` (with
  `ION_OF_NOTES_PERF=1`) measures and asserts:
  - 16 alternating collaborative edits and authoritative REST replacements on
    a 20-block page: state growth, replacement p50/p95 and allocation;
  - returning client with the original state vector catches up through all
    replacements with exact final title;
  - four simultaneous clients editing distinct blocks converge after applying
    updates;
  - nested blocks (32 parents x 2 children) with 48 page properties sync and
    reseed;
  - deleted block history state size before/after replacement.
- Correctness assertions verify convergence and exact final text/title.
- No history compaction protocol change is introduced before release-host
  evidence; baseline is recorded for future comparison.

## Measurements (debug, Windows x86_64, 2026-12-27)

| Workload | Measurement |
| --- | --- |
| Long-lived 20-block page, 16 rounds | initial state 15,486 B -> final 17,418 B; replacement p50 4.41 ms, p95 5.25 ms; alloc first 316,891 B -> last 420,861 B |
| Returning client catch-up | 3,357 B diff, 1.0 ms, 26,364 B alloc; exact final title |
| Four simultaneous clients | 1.1 ms apply, 344,733 B alloc; all block edits converge |
| Nested blocks + 48 properties | sync state 80,689 B, 16.7 ms / 1,073,683 B; reseed 20.4 ms / 1,950,486 B |
| Deleted history | state 17,418 B before -> 6,946 B after truncating 15 blocks and reseeding |

The long-lived replacement p50 remains small and allocation grows modestly
across rounds (delta updates only); the 5,000-block single-document copy cost
from spec 504 remains the known worst case. Deleted block text roots did not
leave unbounded retained state in this scenario.

## Implementation

- `tests/perf.rs` adds the long-lived workload matrix and convergence helper.
  No production code change.

## Verification

`ION_OF_NOTES_PERF=1 cargo test --locked --no-default-features --test perf
perf_crdt_long_lived_workload_matrix -- --exact --nocapture` passed.

## Residual limitations

- Measurements above are debug-profile; release-host confirmation should use
  the same test before any compaction/checkpoint protocol decision.
- History compaction remains a separate architecture decision affecting
  stale-client resynchronization semantics.
