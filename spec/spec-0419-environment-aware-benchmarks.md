# Spec 419 — Environment-aware benchmark comparison and bytes regression

## Purpose and evidence

Resolve R7-11. Comparison ignores OS/CPU/threads/profile/schema and per-scenario
`bytes`; scheduled CI compares Windows 12-thread baseline against Ubuntu
runner. Baseline commit is `local`.

## Acceptance criteria

- Comparison classifies environment mismatches (profile, os, cpu, threads, schema) as incompatible or explicitly-approved, not comparable.
- Baselines are keyed/refreshed per environment class; CI uses a baseline generated on the same runner image and records a real commit/environment.
- `bytes` per scenario is compared with explicit budget/report and fails on unexpected increase when both sides record it.
- Tests cover environment mismatch/rejection/approval, bytes regression, matching pass, and workflow/test baseline metadata; docs explain refresh.

## Test scenarios (written before implementation)

- `tests/bench_compare.rs` / `tests/bench_report.rs` — environment and bytes cases.
- `tests/deployment.rs` — performance workflow metadata assertions.

## Design

Extend `ComparisonReport` compatibility validation with artifact environment fields and optional approval helper; add byte delta/regression field; update baseline records/CI workflow and docs.

## Plan

- [x] Add environment/bytes comparability logic and report fields.
- [x] Create matching environment baseline and update CI workflow.
- [x] Add tests and docs.

## Verification

- Green, `cargo test --locked --no-default-features --test bench_compare --test bench_report --test deployment`.
- Environment mismatches (schema/OS/profile/CPU/threads) fail unless
  explicitly approved; byte increases fail under an explicit budget when both
  artifacts record bytes; `perf/baseline.json` records a real commit and host
  environment; the performance workflow pins `ubuntu-24.04`, restores/saves a
  matching runner-image baseline and bootstraps honestly when none exists.
