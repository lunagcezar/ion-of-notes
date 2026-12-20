mod common;

use ion_of_notes::benchmark::{
    ARTIFACT_SCHEMA, BenchmarkArtifact, ScenarioMeasurement, available_threads, compare_artifacts,
    compare_artifacts_with_budgets, compare_artifacts_with_environment_approval, cpu_model,
    read_artifact, write_artifact,
};
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::WorkspaceServer;
use std::time::Instant;

fn sample(mut run: impl FnMut()) -> (f64, f64) {
    let mut values = Vec::with_capacity(25);
    for _ in 0..25 {
        let start = Instant::now();
        run();
        values.push(start.elapsed().as_secs_f64() * 1_000_000.0);
    }
    values.sort_by(|a, b| a.total_cmp(b));
    (values[12], values[23])
}

#[test]
fn benchmark_artifact_roundtrip_and_regression_threshold() {
    let dir = common::temp_dir("bench-artifact");
    let path = dir.join("artifact.json");
    let baseline = BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: "abc".into(),
        rust_version: "1.100.1".into(),
        os: "test".into(),
        profile: "test".into(),
        cpu: "test-cpu".into(),
        threads: 8,
        fixture: "unit".into(),
        generated_at: "2026-12-19T00:00:00Z".into(),
        scenarios: vec![ScenarioMeasurement {
            name: "search".into(),
            unit: "us".into(),
            p50: 10.0,
            p95: 20.0,
            samples: 25,
            bytes: None,
        }],
    };
    write_artifact(&path, &baseline).expect("write");
    assert_eq!(read_artifact(&path).expect("read"), baseline);
    let current = BenchmarkArtifact {
        scenarios: vec![ScenarioMeasurement {
            p95: 24.0,
            ..baseline.scenarios[0].clone()
        }],
        ..baseline.clone()
    };
    assert!(compare_artifacts(&baseline, &current, 20.0).is_pass());
    let slower = BenchmarkArtifact {
        scenarios: vec![ScenarioMeasurement {
            p95: 40.0,
            ..baseline.scenarios[0].clone()
        }],
        ..baseline.clone()
    };
    let report = compare_artifacts(&baseline, &slower, 20.0);
    assert_eq!(report.regressions.len(), 1);
    assert_eq!(report.regressions[0].scenario, "search");
    assert!(!report.is_pass());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opt_in_benchmark_writes_artifact_and_checks_optional_baseline() {
    if std::env::var("ION_OF_NOTES_BENCH").ok().as_deref() != Some("1") {
        return;
    }
    let mut workspace = Workspace::new("bench");
    for page_index in 0..20 {
        let id = format!("bench-{page_index}");
        let mut page = Page::new(&id, format!("Bench {page_index}"), "");
        page.blocks = (0..50)
            .map(|block| {
                Block::new(
                    format!("{id}-b{block}"),
                    BlockKind::Paragraph,
                    format!("searchable benchmark token{block} page {page_index}"),
                )
            })
            .collect();
        workspace.add_page(page).expect("page");
    }
    let first = workspace.pages[0].id.clone();
    let (search_p50, search_p95) = sample(|| {
        let _ = std::hint::black_box(workspace.search("token7"));
    });
    let (serialize_p50, serialize_p95) = sample(|| {
        let _ = std::hint::black_box(serde_json::to_string(&workspace).expect("serialize"));
    });
    let mut server = WorkspaceServer::new(workspace.clone());
    let (sync_p50, sync_p95) = sample(|| {
        let _ = std::hint::black_box(server.crdt_sync(&first, None).expect("sync"));
    });
    let artifact = BenchmarkArtifact {
        schema: ARTIFACT_SCHEMA,
        commit: std::env::var("GITHUB_SHA").unwrap_or_else(|_| "local".into()),
        rust_version: "1.100.1".into(),
        os: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .into(),
        cpu: cpu_model(),
        threads: available_threads(),
        fixture: "20 pages x 50 blocks (1000 blocks), 25 samples/scenario".into(),
        generated_at: jiff::Timestamp::now().to_string(),
        scenarios: vec![
            ScenarioMeasurement {
                name: "search".into(),
                unit: "us".into(),
                p50: search_p50,
                p95: search_p95,
                samples: 25,
                bytes: None,
            },
            ScenarioMeasurement {
                name: "serialize".into(),
                unit: "us".into(),
                p50: serialize_p50,
                p95: serialize_p95,
                samples: 25,
                bytes: Some(serde_json::to_string(&workspace).unwrap().len() as u64),
            },
            ScenarioMeasurement {
                name: "crdt_sync".into(),
                unit: "us".into(),
                p50: sync_p50,
                p95: sync_p95,
                samples: 25,
                bytes: None,
            },
        ],
    };
    let out = std::env::var("ION_OF_NOTES_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("target/bench/latest.json"));
    write_artifact(&out, &artifact).expect("write artifact");
    if let Ok(baseline_path) = std::env::var("ION_OF_NOTES_BENCH_BASELINE") {
        let baseline = read_artifact(std::path::Path::new(&baseline_path)).expect("baseline");
        let threshold = std::env::var("ION_OF_NOTES_BENCH_MAX_REGRESSION")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(25.0);
        let bytes_threshold = std::env::var("ION_OF_NOTES_BENCH_MAX_BYTES_REGRESSION")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(threshold);
        let report = if std::env::var("ION_OF_NOTES_BENCH_APPROVE_ENVIRONMENT")
            .ok()
            .as_deref()
            == Some("1")
        {
            compare_artifacts_with_environment_approval(&baseline, &artifact, threshold)
        } else {
            compare_artifacts_with_budgets(&baseline, &artifact, threshold, bytes_threshold)
        };
        for line in report.summary() {
            println!("benchmark comparison: {line}");
        }
        assert!(
            report.is_pass(),
            "benchmark comparison did not pass: {report:?}"
        );
    }
    println!("benchmark artifact written to {}", out.display());
}
