# Spec 469 — Media range seeking, allocation and contention measurements

## Purpose and scope

Complete the media-range performance follow-up to spec 465. The bounded range
contract already has a deterministic byte-count and lock-release regression;
this spec adds an opt-in benchmark matrix over 64 KiB, 1 MiB, 5 MiB and the
complete 50 MiB object, measuring end-to-end HTTP range latency, requested
allocation bytes and asserting that the range path never invokes full-object
reads. The measurements are recorded in the performance roadmap; no runtime
behavior changes unless measurements later justify optimization.

## Evidence

- Spec 465 introduced `ContentStore::read_range`, authorized immutable media
  descriptors and lock release before reads.
- The twelfth review proposed a dedicated measurement of seeking/allocation
  and contention behavior in addition to the functional fixture.
- No release-host media range baseline existed before this spec.

## Acceptance criteria

- Given the opt-in benchmark runs, then it measures HTTP 206 range requests for
  64 KiB, 1 MiB, 5 MiB and 50 MiB against a 50 MiB stored object.
- Given any range request, then the counting content store records exactly the
  requested range bytes and zero full-object `get` calls.
- Given the benchmark completes, then per-size latency and p95 requested
  allocation bytes are printed and recorded in `docs/engineering/performance-roadmap.md`.
- Given the benchmark is not enabled, then the default test invocation skips
  before allocating the 50 MiB fixture.

## Test scenarios

1. `tests/perf.rs` `perf_media_range_reads_matrix` (opt-in
   `ION_OF_NOTES_PERF=1`): uploads a tiny valid video for metadata, replaces
   the stored object with 50 MiB, runs three requests per size through the real
   axum router and counting `ContentStore`, asserts status/length/range bytes
   and zero full `get` reads, prints results.
2. Existing `tests/web.rs` bounded/lock-release fixture and range/auth tests
   remain green.

## Design

- The opt-in test wraps `InMemoryContentStore` in a counting adapter and
  records `range_bytes`, `full_reads` and `full_bytes`.
- Requests use the production `/api/v2/media/blob/{id}` handler and `Range`
  headers; allocation bytes come from the test binary's global allocator.
- Results are reference measurements, not release thresholds; future
  optimization should compare against a release-host run.

## Plan / tasks

- [x] Add opt-in media range benchmark matrix and byte-read assertions.
- [x] Run the benchmark and record measured results.
- [x] Update performance roadmap, spec index and changelog.
- [x] Run perf/web/media tests and quality gates.
