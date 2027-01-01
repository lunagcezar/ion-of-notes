# Spec 0792: Recorded release E2EE, AccessKit, MLS and 10k mutation benchmarks

## Purpose and scope

Close the R30 request for real benchmark execution rather than harness-only
claims. The corrected opt-in release harness was run at default sizes for E2EE
conflict reconciliation, encrypted catalog encrypt/decrypt, MLS group creation,
desktop AccessKit projection and the new 10k-page incremental mutation
benchmark. The corrected default-size revision/traffic/receipt harness was also
run. Results below are recorded from this host; timing numbers are informative
for this environment and not cross-host gates.

## Evidence used

- `ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture --test-threads=1`
- `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`
- Large benchmark fixtures use `Plan::Business` so the Free multi-member
  1,000-block cap does not reject edits in 1,000+ block test workspaces.

## Acceptance criteria

- **Given** the full release harness, **then** E2EE conflict blocks 100/1,000/
  5,000 report exactly that many controller conflicts while retaining the
  local draft.
- **Given** encrypted catalogs 50/200/500 pages, **then** encrypt and decrypt
  complete and report measured release milliseconds.
- **Given** MLS groups 50/200/1,000, **then** group creation completes and
  reports measured release milliseconds.
- **Given** AccessKit frames for 100/1,000/5,000 blocks, **then** node counts
  are asserted as chrome + exactly one block node per block and measured.
- **Given** the 10,000-page SQLite-backed workspace, **then** 20 incremental
  v2 page PATCH mutations complete with p50/p95 latency, edit-token advancement
  and durable reopen verification.
- **Given** default revision scenarios, **then** digest/fingerprint,
  SQLite-receipt and real-Axum traffic measurements complete at default sizes.

## Test scenarios

- `tests/release_perf.rs` (3 tests, all default sizes).
- `tests/revision_perf.rs` (3 tests, default scenarios/traffic/receipts).

## Plan and task list

1. Fix business-plan fixture setting for benchmark workspaces over 1,000
   blocks in revision/traffic and incremental mutation harnesses.
2. Execute the full default-size release and revision harnesses.
3. Record exact measured results and commit.

## Verification

Release harness (`1 passed` each; debug host warnings are pre-existing unused
UI helper warnings, release tests passed):

| Workload | Measured |
| --- | --- |
| E2EE controller conflicts 100 / 1,000 / 5,000 blocks | 100 / 1,000 / 5,000 conflicts; 0.10 / 0.45 / 2.51 ms |
| E2EE catalog 50 / 200 / 500 pages | encrypt 0.20 / 0.66 / 1.64 ms; decrypt 0.25 / 0.85 / 2.15 ms |
| MLS groups 50 / 200 / 1,000 | 4.16 / 14.15 / 95.28 ms |
| AccessKit 100 / 1,000 / 5,000 blocks (5 frames) | nodes 130 / 1,030 / 5,030; block nodes 100 / 1,000 / 5,000; 14.40 / 13.28 / 13.91 ms |
| Incremental mutation 10,000 pages, 20 PATCH, 1,060 request bytes | p50 11.797 ms, p95 12.039 ms; token and SQLite reopen verified |

Revision/traffic harness (debug profile):

| Workload | Measured |
| --- | --- |
| Snapshot digest 100 / 1,000 / 10,000 pages | p50 2.90 / 28.41 / 282.47 ms, p95 2.92 / 28.71 / 284.52 ms |
| Fingerprint 100 / 1,000 / 10,000 pages | p50 0.78 / 7.35 / 72.29 ms, p95 0.80 / 7.78 / 73.69 ms |
| SQLite receipts 10 / 100 / 1,000 | 0.90 / 4.69 / 47.73 ms; 2,240 / 22,490 / 225,890 serialized payload bytes |
| Real Axum traffic 10 KiB / 1 MiB / 10 MiB | workspaces 17,431 / 996,127 / 9,877,039 bytes; PATCH req/resp 1,020/1,060 bytes; confirmation 17,484 / 996,180 / 9,877,092 bytes; PATCH 3.45 / 30.72 / 277.17 ms; confirmation 1.53 / 22.70 / 209.33 ms |
