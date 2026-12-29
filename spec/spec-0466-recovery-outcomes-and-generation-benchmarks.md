# Spec 466 — Distributed recovery outcomes, metrics and generation benchmarks

## Purpose and scope

Resolve twelfth-review findings R12-10 and R12-09. Distributed reseed handling
now classifies each outcome with `ReseedOutcome` and records cumulative
recovery metrics exposed on `/metrics`; fallback actions are explicit rather
than a single warning. The CRDT generation fingerprint/reconstruction matrix
is measured through an opt-in benchmark with allocations and latency, and
repeated authoritative replacement correctness is guarded by a permanent
integration test. No fingerprint optimization is applied before measurement;
the recorded baseline shows the current cost and allocation growth.

## Evidence

- `src/server/cluster.rs` used a single set of applied page ids plus warning
  logs for missing updates, invalid updates, incompatible updates and local
  reconstruction failures.
- `/metrics` exposed operational counters but no cluster recovery outcomes or
  latency.
- `src/server/crdt.rs` `document_fingerprint` traverses roots/maps/text,
  sorts entries and state-vector entries; there was no dedicated generation
  benchmark matrix.

## Acceptance criteria

- Given each recovery condition, then the server records a distinct
  `ReseedOutcome` (`Applied`, `NoLocalDocument`,
  `MissingAuthoritativeUpdate`, `InvalidUpdate`, `IncompatibleGeneration`,
  `RequiresReload`) and an explicit fallback decision.
- Given cluster recovery activity, then `/metrics` exposes authoritative
  reseed applications, missing updates, local reconstructions, incompatible
  generations, documents requiring reload, failures, completion count/latency
  and outstanding recoveries.
- Given a reset recovery completes, then completion count increments, latency
  is recorded and outstanding recoveries returns to zero.
- Given repeated authoritative REST replacements, then returning clients
  converge to exact text without duplication (permanent regression).
- Given the opt-in performance matrix runs, then it measures small, 5,000-block
  and large database pages, 100 initialized documents, reset reconstruction and
  repeated replacements with latency and requested allocation bytes.

## Test scenarios (written before implementation)

1. `tests/cluster.rs` `cluster_recovery_metrics_classify_outcomes_and_reset_latency`:
   public `RecoveryMetrics::record` classification, invalid carried reseed in a
   cluster event, authoritative reload and reset recovery latency/completion.
2. `tests/web.rs` `metrics_route_exposes_prometheus_text` asserts every new
   cluster recovery metric family.
3. `tests/crdt.rs` `repeated_authoritative_replacements_converge_returning_clients`
   performs six replacements and returning-client syncs with exact content.
4. `tests/perf.rs` `perf_crdt_generation_reconstruction_matrix` (opt-in
   `ION_OF_NOTES_PERF=1`) prints the scenario matrix and allocation growth.

## Design

- `RecoveryMetrics` and `ReseedOutcome` live in `cluster/recovery.rs` and are
  re-exported from `cluster`; `WorkspaceServer` owns cumulative counters and
  exposes `cluster_recovery_metrics()`.
- Event application records each outcome and applies explicit decisions:
  authoritative reload extends applied pages; missing authoritative updates
  increment missing metric; local reseed success increments reconstruction;
  failure drops the cache and records `RequiresReload` plus recovery failure.
- Reset recovery begins/completes with elapsed timing; successful fallback
  increments reconstruction count per page, failure counts reload-required
  pages and recovery failures.
- `/metrics` exposes `ion_of_notes_cluster_reseed_*`,
  `ion_of_notes_cluster_local_generation_reconstructions_total`,
  `ion_of_notes_cluster_incompatible_generations_total`,
  `ion_of_notes_cluster_documents_requiring_reload_total`,
  `ion_of_notes_cluster_recovery_failures_total`,
  `ion_of_notes_cluster_recovery_completed_total`,
  `ion_of_notes_cluster_recovery_latency_microseconds_{total,max}` and
  `ion_of_notes_cluster_recovery_outstanding`.
- `docs/engineering/performance-roadmap.md` records the measured matrix and notes the
  debug-profile scope and repeated-replacement allocation growth.

## Verification measurements (dev test profile, Windows x86_64, 2026-12-21)

| Scenario | Latency | Requested allocation bytes |
| --- | ---: | ---: |
| Small collaborative page reseed | 1.3 ms | 181,710 |
| 5,000-block page reseed | 342.3 ms | 93,001,693 |
| Large database page (1,000 rows) reseed | 26.5 ms | 9,276,057 |
| 100 initialized documents workspace replacement | 44.5 ms | 9,334,982 |
| 100-document reset reconstruction | 40.5 ms | 9,341,442 |
| Repeated replacements p50 | 1.8 ms | first 362,811, last 500,691 |

## Plan / tasks

- [x] Add outcome/metrics and benchmark tests.
- [x] Implement typed outcomes, counters, latency tracking and `/metrics`.
- [x] Add opt-in generation benchmark matrix and record measurements.
- [x] Update review ledger, performance roadmap, spec index and changelog.
- [x] Run cluster/web/crdt/perf tests and quality gates.
