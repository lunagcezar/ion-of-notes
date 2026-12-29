# Reproducible benchmark and comparison protocol

This document defines how Ion of Notes measures its own performance and how
future public comparisons with other workspace applications must be run. It
records the method, not competitor numbers: no cross-application claim is made
until the same documented workload, hardware and measurement method have been
executed on both applications.

## 1. What is already measured

The repository contains opt-in benchmarks and recorded historical results in
[the performance roadmap](performance-roadmap.md) (`docs/engineering/performance-roadmap.md`):

- `tests/perf.rs` (`ION_OF_NOTES_PERF=1`) measures local workspace load,
  edits, search, history, CRDT projection and media range reads.
- `tests/load.rs` (`ION_OF_NOTES_LOAD=1`) measures concurrent read/write
  latency under the workspace lock.
- `tests/bench_report.rs` writes a machine-readable
  `target/bench/artifact.json` and the scheduled workflow compares it against a
  matching runner-image baseline.
- `tests/bench_compare.rs` enforces the benchmark artifact schema and
  regression thresholds.
- PostgreSQL matrices (`postgres_perf`/`multi_node_postgres`) are opt-in and
  use the documented environment variables; they are not part of the default
  gate.

The default test gate verifies behavior, not wall-clock performance. Timing
assertions remain opt-in and diagnostic because runner scheduling varies.

## 2. Required fields for a comparable report

Every published report must record:

1. Commit SHA, package version and build profile (`release` preferred).
2. OS, architecture, CPU model, physical core count, RAM class, filesystem and
   whether storage is local or network-backed.
3. Whether the server is desktop local, single-node SQLite, or clustered
   PostgreSQL/Redis; include the schema version and adapter versions.
4. The exact fixture generator, workspace size (pages, blocks, properties,
   rows), collaboration participant count and history retention.
5. Workload name and operation count, warm-up count, sample count and
   percentile method (nearest-rank p95 for the existing harness), plus
   allocated/retained bytes separately from resident memory.
6. The exact command and output artifact path/hash.
7. For external comparisons: competitor version/tag, installation method,
   configuration, CPU/RAM quotas and any disabled features, with the same
   document corpus and operations.

Do not present allocator totals as resident memory, and do not compare a
debug/development build with another application's release build.

## 3. Comparison protocol

For any public comparison:

1. Freeze one commit and one release artifact for Ion of Notes.
2. Run the local baseline commands on the target machine first and store the
   complete artifacts (do not copy historical Windows numbers as if they were
   measured on the comparison host).
3. Run each workload three times in alternating application order to reduce
   warm-cache bias; keep the fixtures identical and checksum them.
4. Report median and p95 for user-visible actions (open workspace, search,
   edit/save, switch page, reload after peer edit) and
   throughput/allocation for batch operations separately.
5. State what was not measured (for example Electron memory, Android IME
   latency, multi-node network partitions) and do not infer it from the stack
   choice.
6. Keep the raw JSON/log artifacts with the report; a claim without a
   reproducible command and fixture is not a benchmark result.

Example local commands:

```sh
ION_OF_NOTES_PERF=1 cargo test --locked --release --no-default-features --test perf -- --nocapture --test-threads=1
ION_OF_NOTES_LOAD=1 cargo test --locked --release --no-default-features --test load -- --nocapture --test-threads=1
ION_OF_NOTES_BENCH=1 ION_OF_NOTES_BENCH_OUT=target/bench/artifact.json \
  cargo test --locked --release --no-default-features --test bench_report -- --nocapture --test-threads=1
```

The protocol is intentionally conservative: "Rust instead of Electron" is a
deployment/dependency difference, not a performance result.
