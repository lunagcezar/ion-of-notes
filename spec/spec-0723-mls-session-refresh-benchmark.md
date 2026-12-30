# Spec 0723 — MLS session refresh benchmark

## Purpose and evidence

R22-08 found that the existing mixed-failure measurement exercises
checkpoint restore and group lookups only. Add an opt-in benchmark through
the public sharing session and identify the older measurement as a
microbenchmark.

## Acceptance criteria

- Given a catalog of shared encrypted pages, when the benchmark runs, then
  it measures device and page reads, MLS synchronization, publishing checks,
  decryption and credential checkpointing through `SharingSession::refresh`.
- Given pruned deliveries on a known fraction of pages, when the recipient
  refreshes, then the benchmark checks the exact successful pages and
  reports every pruned page as a recovery issue.
- Given a healthy catalog, then the benchmark reports cold refresh and warm
  refresh separately using at least 20 samples per measurement.

## Test scenarios and plan

1. Provision real MLS shares using the existing local sharing test server.
2. Deliver complete histories or a deterministic pruned-history view through
   the in-process transport. Reset the recipient checkpoint between samples.
3. Observe P50 and nearest-rank P95. Run the opt-in test and the default suite.
   The transport benchmark exercises the in-process adapter.

## Verification

The earlier microbenchmark only looked up state in initialized groups. The
new fixture replenishes its one-time recipient KeyPackage between grants so
the measured session starts from a real enrolled device and a pre-join
checkpoint. The same catalog normalization runs for every workload.

```sh
ION_OF_NOTES_PERF_MLS_SESSION=1 ION_OF_NOTES_PERF_MLS_SESSION_GROUPS=10 \
  cargo test --locked --no-default-features --test e2ee_sharing mls_session_refresh_benchmark -- --nocapture
```

The Linux x86_64 debug run passed, with 20 samples after warm-up per
workload. The [performance roadmap](../docs/engineering/performance-roadmap.md#mls-sharing-session-refresh-spec-0723)
records the P50 and P95. The workspace all-targets suite passed 1,044 tests
across 99 targets. Formatting and both Clippy profiles passed.
