mod common;

use ion_of_notes::benchmark::{compare_artifacts, read_artifact};
use std::path::PathBuf;

/// Compare a freshly produced benchmark artifact against the stored baseline.
///
/// Opt-in via `ION_OF_NOTES_BENCH_CURRENT`; the scheduled workflow sets the
/// baseline path and regression percentage. The default test gate has no
/// current artifact and exits without touching timing-sensitive code.
#[test]
fn stored_baseline_comparison_classifies_regressions() {
    let Ok(current_path) = std::env::var("ION_OF_NOTES_BENCH_CURRENT") else {
        return;
    };
    let baseline_path = std::env::var("ION_OF_NOTES_BENCH_BASELINE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("perf/baseline.json"));
    let threshold = std::env::var("ION_OF_NOTES_BENCH_MAX_REGRESSION")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(50.0);
    let baseline = read_artifact(&baseline_path).expect("read stored performance baseline");
    let current = read_artifact(&PathBuf::from(&current_path)).expect("read current artifact");
    let mut summary = Vec::new();
    for scenario in &current.scenarios {
        let previous = baseline
            .scenarios
            .iter()
            .find(|item| item.name == scenario.name && item.unit == scenario.unit);
        match previous {
            Some(previous) if previous.p95 > 0.0 => {
                let change = ((scenario.p95 - previous.p95) / previous.p95) * 100.0;
                summary.push(format!(
                    "{}: p95 {:.1}{} -> {:.1}{} ({:+.1}%)",
                    scenario.name, previous.p95, previous.unit, scenario.p95, scenario.unit, change
                ));
            }
            Some(_) => summary.push(format!("{}: baseline p95 is zero", scenario.name)),
            None => summary.push(format!("{}: new scenario (no baseline)", scenario.name)),
        }
    }
    for line in &summary {
        println!("benchmark comparison: {line}");
    }
    let regressions = compare_artifacts(&baseline, &current, threshold);
    assert!(
        regressions.is_empty(),
        "performance regressions beyond {threshold}% vs {}: {regressions:?}",
        baseline_path.display()
    );
}

#[test]
fn comparison_distinguishes_within_threshold_regression_and_missing_baseline() {
    use ion_of_notes::benchmark::{ARTIFACT_SCHEMA, BenchmarkArtifact, ScenarioMeasurement};
    let scenario = |name: &str, p95: f64| ScenarioMeasurement {
        name: name.into(),
        unit: "us".into(),
        p50: p95 / 2.0,
        p95,
        samples: 25,
        bytes: None,
    };
    let artifact = |scenarios: Vec<ScenarioMeasurement>| BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: "abc".into(),
        rust_version: "1.100.1".into(),
        os: "test".into(),
        profile: "release".into(),
        cpu: "test".into(),
        threads: 4,
        fixture: "unit".into(),
        generated_at: "2026-12-19T00:00:00Z".into(),
        scenarios,
    };
    let baseline = artifact(vec![
        scenario("search", 100.0),
        scenario("serialize", 100.0),
    ]);
    let within = artifact(vec![
        scenario("search", 120.0),
        scenario("serialize", 140.0),
        scenario("new", 999.0),
    ]);
    assert!(compare_artifacts(&baseline, &within, 50.0).is_empty());
    let slower = artifact(vec![scenario("search", 200.0)]);
    let regressions = compare_artifacts(&baseline, &slower, 50.0);
    assert_eq!(regressions.len(), 1);
    assert_eq!(regressions[0].scenario, "search");
    // A missing baseline (no matching scenario) is informational, not a fail.
    let empty = artifact(Vec::new());
    assert!(compare_artifacts(&empty, &slower, 50.0).is_empty());
}
