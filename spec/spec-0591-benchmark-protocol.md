# Spec 591 — Reproducible benchmark and comparison protocol

## Scope and evidence

The audit noted that existing benchmarks are project-recorded and cannot be
used to claim superiority over other applications without comparable workloads
and environments. This P2 item makes the measurement and publication rules
explicit before any public comparative claim.

## Acceptance and tests

- Given the benchmarking guide, then it names the existing opt-in harnesses
  (`perf`, `load`, `bench_report`, `bench_compare`, PostgreSQL matrices), the
  artifact path, build/profile requirements and percentiles.
- Given a candidate public report, then the protocol requires commit,
  environment/CPU/filesystem details, server topology/schema version, exact
  fixture size/generator, warm-up/sample count, allocation vs resident memory,
  exact commands/artifact hashes and alternating-order runs with checksums.
- Given external applications, then the protocol requires the same corpus,
  operations, configuration and host, and forbids inferring results from
  language or UI toolkit choice.
- Given the performance roadmap, then it links the protocol from its entry
  point.

## Plan

Add `docs/engineering/benchmarking.md`, link it from the performance roadmap, add a
documentation drift test in `tests/bench_protocol.rs`, record the requirement
and changelog.
