//! Reproducible benchmark protocol documentation checks (spec 591).

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn benchmark_protocol_requires_reproducible_environment_fixtures_and_artifacts() {
    let protocol = read("docs/engineering/benchmarking.md");
    for marker in [
        "target/bench/artifact.json",
        "ION_OF_NOTES_PERF=1",
        "ION_OF_NOTES_LOAD=1",
        "ION_OF_NOTES_BENCH=1",
        "nearest-rank",
        "p95",
        "commit SHA",
        "CPU model",
        "physical core count",
        "fixture generator",
        "warm-up",
        "three times in alternating application order",
        "checksum",
        "not measured",
        "resident memory",
        "not a performance result",
        "docs/engineering/performance-roadmap.md",
    ] {
        assert!(
            protocol.to_lowercase().contains(&marker.to_lowercase()),
            "benchmark protocol is missing {marker}"
        );
    }
    let roadmap = read("docs/engineering/performance-roadmap.md");
    assert!(roadmap.contains("benchmarking.md"));
    assert!(root().join("tests/bench_report.rs").exists());
    assert!(root().join("tests/bench_compare.rs").exists());
}
