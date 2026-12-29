# Spec 392 — Correlated tail latency and lock-duration measurements

## Purpose and evidence

The sixth review (§7.2) noted that the existing write-contention harness
recorded request and mutex-wait percentiles independently. Percentiles alone
could not establish that the same operations produced both tails, and lock
hold durations, operation families, sustained workloads, slow persistence,
large media, authentication and webhook queueing were not measured.

## Acceptance criteria

- Given a measured request, when it runs, then the harness records request
  duration, mutex wait and lock hold for that same operation and prints p50,
  p95, p99 and maximum for each.
- Given mixed traffic, when results are reported, then read and write
  operation families are separated and tail overlap counts show how many
  p99-request operations also had p99 wait or hold durations.
- Given scenarios for sustained traffic, snapshot publication, slow
  persistence, large media uploads, authenticated reads and queued webhook
  writes, when the opt-in harness runs, then each scenario completes without
  rate-limit or plan-limit interference and prints its measurements.
- The default test gate performs no timing and stays unchanged.

## Test scenarios (written before implementation)

- `tests/write_coordination.rs` opt-in harness with `ION_OF_NOTES_WRITE_BENCH=1`
  covering the correlated metrics and all listed scenarios.

## Design

Keep the measurement-only harness in `tests/write_coordination.rs`. Record a
`Sample { family, request, wait, hold }` per request, report per family with
correlated tail-overlap counts, and add scenarios using public server and store
interfaces. Benchmark servers explicitly use the Business plan and huge
rate-limit budgets so the harness measures coordination, not admission limits.

## Plan / tasks

- [x] Replace independent percentile collection with correlated per-request
  samples and per-family reports.
- [x] Add sustained, snapshot, slow-persistence, media, authentication and
  webhook scenarios.
- [x] Run the default no-op gate and the opt-in harness; document results and
  limitations.
- [x] Commit the spec.

## Verification

- Green, `cargo test --locked --no-default-features --test write_coordination` —
  default gate remains a no-op pass.
- Green, `ION_OF_NOTES_WRITE_BENCH=1 cargo test --locked --no-default-features
  --test write_coordination -- --nocapture` (debug profile smoke) — all
  scenarios completed and printed correlated family metrics.
- Limitation: a release-profile measurement and sustained long-duration soak
  were not run in this session; the debug figures are not recorded as a
  baseline.
