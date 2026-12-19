mod common;

use ion_of_notes::benchmark::{
    ARTIFACT_SCHEMA, BenchmarkArtifact, ComparisonStatus, ScenarioMeasurement, compare_artifacts,
    compare_artifacts_with_fixture_approval, read_artifact,
};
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
    let report = compare_artifacts(&baseline, &current, threshold);
    for line in report.summary() {
        println!("benchmark comparison: {line}");
    }
    assert!(
        report.is_pass(),
        "benchmark comparison did not pass against {}: {:?}",
        baseline_path.display(),
        report
    );
}

#[test]
fn comparison_separates_coverage_compatibility_and_latency_results() {
    let scenario = |name: &str, unit: &str, p95: f64, samples: usize| ScenarioMeasurement {
        name: name.into(),
        unit: unit.into(),
        p50: p95 / 2.0,
        p95,
        samples,
        bytes: None,
    };
    let artifact = |fixture: &str, scenarios: Vec<ScenarioMeasurement>| BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: "abc".into(),
        rust_version: "1.100.1".into(),
        os: "test".into(),
        profile: "release".into(),
        cpu: "test".into(),
        threads: 4,
        fixture: fixture.into(),
        generated_at: "2026-12-19T00:00:00Z".into(),
        scenarios,
    };
    let baseline = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 100.0, 25),
            scenario("serialize", "us", 100.0, 25),
        ],
    );

    let within = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 120.0, 25),
            scenario("serialize", "us", 140.0, 25),
        ],
    );
    let pass = compare_artifacts(&baseline, &within, 50.0);
    assert_eq!(pass.status, ComparisonStatus::Pass);
    assert!(pass.is_pass());
    assert!(pass.regressions.is_empty());
    assert!(pass.missing_scenarios.is_empty());

    let new_scenario = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 120.0, 25),
            scenario("serialize", "us", 140.0, 25),
            scenario("new", "us", 999.0, 25),
        ],
    );
    let needs_baseline = compare_artifacts(&baseline, &new_scenario, 50.0);
    assert_eq!(needs_baseline.status, ComparisonStatus::NeedsBaseline);
    assert_eq!(needs_baseline.new_scenarios, vec!["new".to_string()]);
    assert!(needs_baseline.regressions.is_empty());
    assert!(!needs_baseline.is_pass());

    let missing = artifact("unit fixture", vec![scenario("search", "us", 120.0, 25)]);
    let incomplete = compare_artifacts(&baseline, &missing, 50.0);
    assert_eq!(incomplete.status, ComparisonStatus::Fail);
    assert_eq!(incomplete.missing_scenarios, vec!["serialize".to_string()]);

    let slower = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 200.0, 25),
            scenario("serialize", "us", 100.0, 25),
        ],
    );
    let regression = compare_artifacts(&baseline, &slower, 50.0);
    assert_eq!(regression.status, ComparisonStatus::Fail);
    assert_eq!(regression.regressions.len(), 1);
    assert_eq!(regression.regressions[0].scenario, "search");
    assert!(regression.missing_scenarios.is_empty());

    let changed_unit = artifact(
        "unit fixture",
        vec![
            scenario("search", "ms", 120.0, 25),
            scenario("serialize", "us", 140.0, 25),
        ],
    );
    let incompatible = compare_artifacts(&baseline, &changed_unit, 50.0);
    assert_eq!(incompatible.status, ComparisonStatus::Fail);
    assert!(
        incompatible
            .incompatible
            .iter()
            .any(|issue| issue.scenario.as_deref() == Some("search")
                && issue.kind == ion_of_notes::benchmark::CompatibilityIssueKind::UnitMismatch)
    );

    let changed_fixture = artifact(
        "another fixture",
        vec![
            scenario("search", "us", 120.0, 25),
            scenario("serialize", "us", 140.0, 25),
        ],
    );
    let fixture_issue = compare_artifacts(&baseline, &changed_fixture, 50.0);
    assert_eq!(fixture_issue.status, ComparisonStatus::Fail);
    assert!(fixture_issue.incompatible.iter().any(
        |issue| issue.kind == ion_of_notes::benchmark::CompatibilityIssueKind::FixtureMismatch
    ));
    let approved = compare_artifacts_with_fixture_approval(&baseline, &changed_fixture, 50.0);
    assert_eq!(approved.status, ComparisonStatus::Pass);

    let duplicate = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 120.0, 25),
            scenario("search", "us", 121.0, 25),
            scenario("serialize", "us", 140.0, 25),
        ],
    );
    let duplicates = compare_artifacts(&baseline, &duplicate, 50.0);
    assert_eq!(duplicates.status, ComparisonStatus::Fail);
    assert!(duplicates.incompatible.iter().any(|issue| {
        issue.kind == ion_of_notes::benchmark::CompatibilityIssueKind::DuplicateCurrent
    }));

    let sparse = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 120.0, 2),
            scenario("serialize", "us", 140.0, 2),
        ],
    );
    let inconclusive = compare_artifacts(&baseline, &sparse, 50.0);
    assert_eq!(inconclusive.status, ComparisonStatus::Inconclusive);
    assert!(!inconclusive.inconclusive.is_empty());

    let invalid_baseline = artifact(
        "unit fixture",
        vec![
            scenario("search", "us", 0.0, 25),
            scenario("serialize", "us", 100.0, 25),
        ],
    );
    let invalid = compare_artifacts(&invalid_baseline, &within, 50.0);
    assert_eq!(invalid.status, ComparisonStatus::Inconclusive);
    assert!(
        invalid
            .inconclusive
            .iter()
            .any(|issue| issue.scenario.as_deref() == Some("search"))
    );

    let no_baseline = artifact("unit fixture", Vec::new());
    let needs_classification = compare_artifacts(&no_baseline, &missing, 50.0);
    assert_eq!(needs_classification.status, ComparisonStatus::NeedsBaseline);
    assert_eq!(
        needs_classification.new_scenarios,
        vec!["search".to_string()]
    );
}
