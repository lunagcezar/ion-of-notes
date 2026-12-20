mod common;

use ion_of_notes::benchmark::{
    ARTIFACT_SCHEMA, BenchmarkArtifact, ComparisonStatus, ScenarioMeasurement, compare_artifacts,
    compare_artifacts_with_budgets, compare_artifacts_with_environment_approval,
    compare_artifacts_with_fixture_approval, read_artifact, write_artifact,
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
    let bytes_threshold = std::env::var("ION_OF_NOTES_BENCH_MAX_BYTES_REGRESSION")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(threshold);
    let current = read_artifact(&PathBuf::from(&current_path)).expect("read current artifact");
    if !baseline_path.exists() {
        if std::env::var("ION_OF_NOTES_BENCH_BOOTSTRAP")
            .ok()
            .as_deref()
            == Some("1")
        {
            write_artifact(&baseline_path, &current).expect("bootstrap matching baseline");
            println!(
                "benchmark baseline bootstrapped for {} at {} (commit {})",
                current.environment_key(),
                baseline_path.display(),
                current.commit
            );
            return;
        }
        panic!(
            "no benchmark baseline at {} for environment {}",
            baseline_path.display(),
            current.environment_key()
        );
    }
    let baseline = read_artifact(&baseline_path).expect("read stored performance baseline");
    let approve_environment = std::env::var("ION_OF_NOTES_BENCH_APPROVE_ENVIRONMENT")
        .ok()
        .as_deref()
        == Some("1");
    let report = if approve_environment {
        compare_artifacts_with_environment_approval(&baseline, &current, threshold)
    } else {
        compare_artifacts_with_budgets(&baseline, &current, threshold, bytes_threshold)
    };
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
fn environment_mismatches_are_rejected_or_explicitly_approved() {
    let scenario = |name: &str, p95: f64| ScenarioMeasurement {
        name: name.into(),
        unit: "us".into(),
        p50: p95 / 2.0,
        p95,
        samples: 25,
        bytes: None,
    };
    let artifact = BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: "abc".into(),
        rust_version: "1.100.1".into(),
        os: "linux-x86_64".into(),
        profile: "release".into(),
        cpu: "runner-cpu".into(),
        threads: 4,
        fixture: "unit fixture".into(),
        generated_at: "2026-12-19T00:00:00Z".into(),
        scenarios: vec![scenario("search", 100.0)],
    };
    let matching = compare_artifacts(&artifact, &artifact, 50.0);
    assert_eq!(matching.status, ComparisonStatus::Pass);
    assert_eq!(
        artifact.environment_key(),
        "s1-linux-x86-64-release-t4-runner-cpu"
    );

    for (label, current) in [
        (
            "schema",
            BenchmarkArtifact {
                schema: 2,
                ..artifact.clone()
            },
        ),
        (
            "profile",
            BenchmarkArtifact {
                profile: "debug".into(),
                ..artifact.clone()
            },
        ),
        (
            "os",
            BenchmarkArtifact {
                os: "windows-x86_64".into(),
                ..artifact.clone()
            },
        ),
        (
            "cpu",
            BenchmarkArtifact {
                cpu: "other-cpu".into(),
                ..artifact.clone()
            },
        ),
        (
            "threads",
            BenchmarkArtifact {
                threads: 12,
                ..artifact.clone()
            },
        ),
    ] {
        let rejected = compare_artifacts(&artifact, &current, 50.0);
        assert_eq!(rejected.status, ComparisonStatus::Fail, "{label} mismatch");
        assert!(!rejected.incompatible.is_empty(), "{label} incompatibility");
        assert!(rejected.is_pass() == false);
        let approved = compare_artifacts_with_environment_approval(&artifact, &current, 50.0);
        assert_eq!(approved.status, ComparisonStatus::Pass, "approved {label}");
        assert!(approved.incompatible.is_empty());
        assert!(!approved.approved.is_empty());
    }
}

#[test]
fn bytes_increases_fail_when_both_artifacts_record_them() {
    let measurement = |bytes: Option<u64>| ScenarioMeasurement {
        name: "serialize".into(),
        unit: "us".into(),
        p50: 10.0,
        p95: 20.0,
        samples: 25,
        bytes,
    };
    let artifact = |bytes: Option<u64>| BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: "abc".into(),
        rust_version: "1.100.1".into(),
        os: "linux-x86_64".into(),
        profile: "release".into(),
        cpu: "runner-cpu".into(),
        threads: 4,
        fixture: "unit fixture".into(),
        generated_at: "2026-12-19T00:00:00Z".into(),
        scenarios: vec![measurement(bytes)],
    };
    let baseline = artifact(Some(1000));
    let matching = compare_artifacts_with_budgets(&baseline, &artifact(Some(1050)), 50.0, 10.0);
    assert_eq!(matching.status, ComparisonStatus::Pass);
    assert_eq!(matching.bytes_budget_percent, 10.0);
    assert!(matching.byte_regressions.is_empty());

    let larger = compare_artifacts_with_budgets(&baseline, &artifact(Some(1200)), 50.0, 10.0);
    assert_eq!(larger.status, ComparisonStatus::Fail);
    assert_eq!(larger.byte_regressions.len(), 1);
    assert_eq!(larger.byte_regressions[0].baseline_bytes, 1000);
    assert_eq!(larger.byte_regressions[0].current_bytes, 1200);
    assert!(
        larger
            .summary()
            .iter()
            .any(|line| line.contains("bytes 1000 -> 1200"))
    );

    let unrecorded = compare_artifacts_with_budgets(&baseline, &artifact(None), 50.0, 10.0);
    assert_eq!(unrecorded.status, ComparisonStatus::Pass);
}

#[test]
fn stored_repository_baseline_records_real_environment_and_commit() {
    let baseline = read_artifact(&PathBuf::from("perf/baseline.json")).expect("stored baseline");
    assert_ne!(baseline.commit, "local");
    assert!(!baseline.os.is_empty());
    assert!(!baseline.cpu.is_empty());
    assert!(baseline.threads > 0);
    assert_eq!(baseline.profile, "release");
    assert!(baseline.environment_key().starts_with("s1-"));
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
