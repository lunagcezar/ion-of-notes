# Spec 0791: Release incremental mutation benchmark for a 10k-page workspace

## Purpose and scope

Close the R30 benchmark-coverage finding for large-workspace incremental
mutations. The opt-in release harness now includes a 10,000-page (configurable)
workspace seeded into real SQLite, then performs a configurable number of v2
full-page PATCH mutations against the synchronous server plus transactional
snapshot store. It measures per-mutation latency (p50/p95), request bytes,
verifies the edit token advances once per mutation, verifies all pages remain
present and confirms the final mutation survives SQLite reopen.

## Evidence used

- R30 benchmark finding: existing revision/traffic measurements did not
  exercise a release-mode incremental mutation against a 10k-page durable
  workspace.
- `tests/release_perf.rs`, spec 0790 corrected harness.

## Acceptance criteria

- **Given** `ION_OF_NOTES_RELEASE_PERF=1`, **then** the benchmark runs with
  default 10,000 pages and 20 mutations; without it the test returns
  immediately.
- **Given** 10,000 pages, **then** workspace construction and SQLite seed use
  batched page replacement rather than quadratic per-page indexing, and the
  benchmark server uses the Business plan so the Free multi-member block cap
  does not reject benchmark edits after 1,000 blocks.
- **Given** each PATCH, **then** the response is a valid v2 page with an
  incremented `edit_revision`, the title changes, and all pages remain.
- **Given** completion, **then** reopening SQLite shows the final title and
  full page count, and the harness prints request bytes plus p50/p95 ms.
- **Given** reduced local verification, **then**
  `ION_OF_NOTES_RELEASE_PERF_MUTATION_PAGES` and
  `ION_OF_NOTES_RELEASE_PERF_MUTATIONS` override the workload size.

## Test scenarios

- `tests/release_perf.rs::release_incremental_mutation_10k_page_benchmark`
- Reduced verification:
  `ION_OF_NOTES_RELEASE_PERF=1 ION_OF_NOTES_RELEASE_PERF_BLOCKS=10 ION_OF_NOTES_RELEASE_PERF_GROUPS=2 ION_OF_NOTES_RELEASE_PERF_MUTATION_PAGES=100 ION_OF_NOTES_RELEASE_PERF_MUTATIONS=3 cargo test --features desktop --test release_perf -- --nocapture --test-threads=1`
- Default 10k release run recorded in spec 0792.

## Plan and task list

1. Add the opt-in incremental mutation benchmark with batched 10k-page fixture
   and real SQLite snapshot store.
2. Verify edit-token advancement, page preservation and reopen durability
   alongside printed latency/bytes.
3. Run reduced debug verification and commit docs.

## Verification

- Green reduced run: 100 pages/3 mutations, request 1,058 bytes, p50/p95
  3.675 ms debug, all three mutations durable after SQLite reopen. Full 10k
  release-profile run is executed and recorded under spec 0792.
