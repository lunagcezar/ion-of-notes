# Spec 0772: Revision, snapshot receipt and remote-edit traffic benchmark

## Purpose and scope

Add an opt-in benchmark harness for the R29 performance matrix: workspace
snapshot digest/fingerprint scaling at 100/1,000/10,000 pages, durable receipt
counts 10/100/1,000 and remote-edit traffic at 10 KiB/1 MiB/10 MiB workspace
sizes. The harness reports p50/p95 timings or byte counts without making the
default gate timing-dependent.

## Evidence used

- R29 performance section: per-PATCH extra workspace fetch and serialization
  for snapshot receipts.

## Acceptance criteria

- **Given** `ION_OF_NOTES_PERF=1`, **then** the benchmark runs and prints
  deterministic size/timing lines; without it tests return immediately.
- **Given** page scenarios, **then** digest and fingerprint timings are
  reported for each configured size.
- **Given** receipt counts and workspace sizes, **then** receipt scale and
  PATCH response vs workspace traffic bytes are reported.

## Test scenarios

- `ION_OF_NOTES_PERF=1 ION_OF_NOTES_REVISION_PERF_SCENARIOS=100,1000 cargo test --no-default-features --test revision_perf -- --nocapture`

## Plan and task list

1. Add workspace/block fixtures and digest/fingerprint sampling.
2. Add receipt-count and workspace-size traffic measurements.
3. Run 100/1,000-page and 10 KiB/1 MiB/10 MiB scenarios and record results in
   the spec/performance docs.

## Verification

- Recorded debug run: 100 pages (digest p50 3.13 ms/p95 3.81 ms, fingerprint
  p50 0.80 ms/p95 1.09 ms), 1,000 pages (digest p50 28.87 ms/p95 29.69 ms,
  fingerprint p50 7.33 ms/p95 7.65 ms); receipts 10/100/1,000 = 0.30/2.86/23.81
  ms; remote workspace traffic 10 KiB/1 MiB/10 MiB cases measured. The 10,000
  page snapshot scenario remains available through the same command and was
  not rerun in this session.
