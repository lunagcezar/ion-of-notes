# Spec 369 - Scheduled performance benchmarks with artifacts and regression tracking

Make performance observable over time: add a scheduled (not per-PR) benchmark
job that runs the existing opt-in workloads, produces machine-readable
artifacts with environment/commit metadata and checks documented thresholds so
regressions are noticed.

## Purpose and scope

- Add/standardize JSON (or CSV) output from the opt-in perf harnesses
  (`tests/perf.rs`, `tests/load.rs`, and collaboration/WebSocket benchmark from
  spec 287) while keeping existing human-readable output/tests.
- Add a scheduled CI workflow (e.g., weekly/nightly or manual dispatch plus
  schedule) on a documented runner: builds release, runs workloads, uploads
  artifacts per commit/run, and compares against a stored baseline or documented
  thresholds; report regressions clearly without making normal PR jobs slow.
- Record environment metadata (OS/CPU/Rust version, commit, build profile,
  threads, fixture sizes) in artifacts; retain artifacts per run.
- Establish initial baselines and regression policy (thresholds vs informational
  first; fail or annotate per documented rule; avoid noisy micro-benchmark
  gates).
- Document how to run locally and how to refresh baselines in
  `docs/engineering/performance-roadmap.md`/`docs/testing.md`.
- Out of scope: continuous production profiling, distributed tracing backend,
  optimizing the measured code itself, per-PR timing assertions.

## Evidence

- `tests/perf.rs` and `tests/load.rs` are opt-in via `ION_OF_NOTES_PERF`/
  `ION_OF_NOTES_LOAD`; `docs/engineering/performance-roadmap.md` §3/§6/§7 lists the missing
  scheduled benchmark job with recorded artifacts; spec 287 benchmark exists.
- Existing CI workflows (GitHub/GitLab) run quality/release gates; no scheduled
  perf workflow exists. Check `.github/workflows` and `.gitlab-ci.yml`.
- Docker is available if the job needs containerized services, but the default
  benchmark fixture is local synthetic and needs no external services.

## Acceptance criteria

- Given the benchmark test targets, when run with a documented output env/flag,
  then they emit a stable machine-readable artifact (per scenario: name,
  workload params, iterations, p50/p95/p99 or documented metrics, bytes/peak
  memory where measured, commit, Rust/toolchain, OS/CPU, profile) while
  existing non-artifact runs remain compatible.
- Given the scheduled workflow is triggered (schedule or manual), when it runs
  on the documented runner, then it executes the release workloads, uploads the
  artifact and records pass/fail/regression summary in the job/README; a normal
  PR run does not execute it.
- Given a previous baseline artifact is available, when a run's metric exceeds
  the documented regression threshold, then the job reports/fails according to
  the chosen policy; equal/better or within noise passes.
- Given baseline data, then it is versioned/documented or stored in CI
  artifacts with a clear refresh procedure; missing baseline produces a
  first-run artifact without false failure.
- Given local execution, a developer can reproduce the artifact with the
  documented command using the same fixture/workload definitions.
- Given docs, `docs/engineering/performance-roadmap.md` links the workflow/artifact format
  and records the first baseline run and environment.

## Test scenarios (written before implementation)

1. Harness output tests: a small/opt-in run writes valid JSON with required
   fields and deterministic scenario names; default `cargo test` does not run
   long benchmarks or emit blocking thresholds.
2. Workflow/deployment tests (`tests/deployment.rs` or equivalent): workflow
   YAML includes schedule/manual trigger, artifact upload, release command and
   threshold check; no PR trigger for the heavy job.
3. Local parser/comparison test: feed two synthetic artifact files and verify
   regression classification (within threshold, regression, missing baseline).
4. Docs check: commands and schema documented.

## Design

- Keep benchmark code in the existing test harness, add a lightweight artifact
  collector to `tests/common` or the perf test itself; use serialization from
  serde_json where possible without adding heavy dependencies to production.
- Use a dedicated benchmark runner label if available; if hardware variance is
  high, compare relative to a same-run repeated control or mark first phase as
  informational before enabling hard failure thresholds. Document the policy.
- Artifacts stored with CI upload; optionally keep a small baseline file in the
  repo only if runner hardware is stable and documented.

## Plan

- [ ] Define artifact schema and regression policy; add failing artifact/
  comparison tests.
- [ ] Implement JSON output in perf/load/collab harnesses.
- [ ] Add scheduled workflow + artifact upload + compare step + docs.
- [ ] Run a local release benchmark and record the first baseline in docs.

## Verification

- Local opt-in benchmark produces schema-valid artifacts; comparison tests pass;
  scheduled workflow is valid/documented; default test gate unaffected;
  performance roadmap shows the baseline and how to reproduce it.
