//! Machine-readable benchmark artifacts and regression comparison (spec-369).

use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

pub const ARTIFACT_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioMeasurement {
    pub name: String,
    pub unit: String,
    pub p50: f64,
    pub p95: f64,
    pub samples: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkArtifact {
    pub schema: u32,
    pub commit: String,
    pub rust_version: String,
    pub os: String,
    pub profile: String,
    /// CPU model or architecture identifier when available.
    #[serde(default)]
    pub cpu: String,
    /// Logical parallelism used by the host at run time.
    #[serde(default)]
    pub threads: usize,
    /// Human-readable fixture/workload description.
    #[serde(default)]
    pub fixture: String,
    /// ISO-8601 timestamp of the run.
    #[serde(default)]
    pub generated_at: String,
    pub scenarios: Vec<ScenarioMeasurement>,
}

impl BenchmarkArtifact {
    /// Stable key for one comparable environment class: schema, OS/arch,
    /// profile, CPU model and logical thread count. Baselines are stored per
    /// key so a Windows developer artifact is never compared to Linux CI.
    pub fn environment_key(&self) -> String {
        fn slug(value: &str) -> String {
            value
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string()
        }
        format!(
            "s{}-{}-{}-t{}-{}",
            self.schema,
            slug(&self.os),
            slug(&self.profile),
            self.threads,
            slug(&self.cpu)
        )
    }
}

/// Describe the host CPU without requiring a native system-information crate.
pub fn cpu_model() -> String {
    if let Ok(value) = std::env::var("PROCESSOR_IDENTIFIER")
        && !value.trim().is_empty()
    {
        return value;
    }
    if let Ok(value) = std::env::var("HOST_CPU")
        && !value.trim().is_empty()
    {
        return value;
    }
    #[cfg(target_os = "linux")]
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        if let Some(model) = text.lines().find_map(|line| {
            line.strip_prefix("model name")
                .and_then(|rest| rest.split_once(':'))
                .map(|(_, value)| value.trim().to_string())
                .filter(|value| !value.is_empty())
        }) {
            return model;
        }
    }
    std::env::consts::ARCH.to_string()
}

pub fn available_threads() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

/// Minimum samples for a comparable percentile measurement.
pub const MIN_SAMPLES: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regression {
    pub scenario: String,
    pub baseline_p95: u64,
    pub current_p95: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByteRegression {
    pub scenario: String,
    pub baseline_bytes: u64,
    pub current_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonStatus {
    Pass,
    NeedsBaseline,
    Inconclusive,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityIssueKind {
    DuplicateBaseline,
    DuplicateCurrent,
    UnitMismatch,
    FixtureMismatch,
    SchemaMismatch,
    ProfileMismatch,
    OsMismatch,
    CpuMismatch,
    ThreadsMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityIssue {
    pub scenario: Option<String>,
    pub kind: CompatibilityIssueKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InconclusiveIssue {
    pub scenario: Option<String>,
    pub reason: String,
}

/// Coverage, compatibility and latency results are kept separate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub status: ComparisonStatus,
    pub matched_scenarios: Vec<String>,
    pub missing_scenarios: Vec<String>,
    pub new_scenarios: Vec<String>,
    pub incompatible: Vec<CompatibilityIssue>,
    #[serde(default)]
    pub approved: Vec<CompatibilityIssue>,
    pub inconclusive: Vec<InconclusiveIssue>,
    pub regressions: Vec<Regression>,
    #[serde(default)]
    pub byte_regressions: Vec<ByteRegression>,
    #[serde(default)]
    pub bytes_budget_percent: f64,
}

/// Explicit approvals for otherwise incompatible comparisons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComparisonApproval {
    pub fixture: bool,
    pub environment: bool,
}

impl ComparisonReport {
    pub fn is_pass(&self) -> bool {
        self.status == ComparisonStatus::Pass
    }

    /// Print-ready lines that keep each comparison category visible.
    pub fn summary(&self) -> Vec<String> {
        let mut lines = vec![format!("status: {:?}", self.status)];
        if !self.matched_scenarios.is_empty() {
            lines.push(format!(
                "comparable scenarios: {}",
                self.matched_scenarios.join(", ")
            ));
        }
        for scenario in &self.missing_scenarios {
            lines.push(format!("{scenario}: missing from the current artifact"));
        }
        for scenario in &self.new_scenarios {
            lines.push(format!(
                "{scenario}: new scenario (request baseline classification)"
            ));
        }
        for issue in &self.incompatible {
            let scenario = issue.scenario.as_deref().unwrap_or("artifact");
            lines.push(format!(
                "{scenario}: incompatible ({:?}): {}",
                issue.kind, issue.detail
            ));
        }
        for issue in &self.approved {
            let scenario = issue.scenario.as_deref().unwrap_or("artifact");
            lines.push(format!(
                "{scenario}: approved ({:?}): {}",
                issue.kind, issue.detail
            ));
        }
        for issue in &self.inconclusive {
            let scenario = issue.scenario.as_deref().unwrap_or("artifact");
            lines.push(format!("{scenario}: inconclusive: {}", issue.reason));
        }
        for regression in &self.regressions {
            lines.push(format!(
                "{}: p95 {} -> {} (above threshold)",
                regression.scenario, regression.baseline_p95, regression.current_p95
            ));
        }
        for regression in &self.byte_regressions {
            lines.push(format!(
                "{}: bytes {} -> {} (budget {}%)",
                regression.scenario,
                regression.baseline_bytes,
                regression.current_bytes,
                self.bytes_budget_percent
            ));
        }
        lines
    }
}

/// Compare matching scenarios with strict fixture and environment compatibility.
pub fn compare_artifacts(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
) -> ComparisonReport {
    compare_with_compatibility(
        baseline,
        current,
        max_percent,
        max_percent,
        ComparisonApproval::default(),
    )
}

/// Compare artifacts with an explicit latency and bytes regression budget.
pub fn compare_artifacts_with_budgets(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
    max_bytes_percent: f64,
) -> ComparisonReport {
    compare_with_compatibility(
        baseline,
        current,
        max_percent,
        max_bytes_percent,
        ComparisonApproval::default(),
    )
}

/// Compare artifacts after explicitly approving a fixture change.
pub fn compare_artifacts_with_fixture_approval(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
) -> ComparisonReport {
    compare_with_compatibility(
        baseline,
        current,
        max_percent,
        max_percent,
        ComparisonApproval {
            fixture: true,
            environment: false,
        },
    )
}

/// Compare artifacts after explicitly approving environment mismatches.
pub fn compare_artifacts_with_environment_approval(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
) -> ComparisonReport {
    compare_with_compatibility(
        baseline,
        current,
        max_percent,
        max_percent,
        ComparisonApproval {
            fixture: false,
            environment: true,
        },
    )
}

/// Compare artifacts with explicit fixture and environment approvals.
pub fn compare_artifacts_with_approval(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
    approval: ComparisonApproval,
) -> ComparisonReport {
    compare_with_compatibility(baseline, current, max_percent, max_percent, approval)
}

fn compare_with_compatibility(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
    max_bytes_percent: f64,
    approval: ComparisonApproval,
) -> ComparisonReport {
    use std::collections::BTreeMap;

    let mut report = ComparisonReport {
        status: ComparisonStatus::Pass,
        matched_scenarios: Vec::new(),
        missing_scenarios: Vec::new(),
        new_scenarios: Vec::new(),
        incompatible: Vec::new(),
        approved: Vec::new(),
        inconclusive: Vec::new(),
        regressions: Vec::new(),
        byte_regressions: Vec::new(),
        bytes_budget_percent: max_bytes_percent,
    };
    if !max_percent.is_finite() || max_percent < 0.0 {
        report.inconclusive.push(InconclusiveIssue {
            scenario: None,
            reason: format!("invalid regression budget {max_percent}"),
        });
    }
    if !max_bytes_percent.is_finite() || max_bytes_percent < 0.0 {
        report.inconclusive.push(InconclusiveIssue {
            scenario: None,
            reason: format!("invalid bytes regression budget {max_bytes_percent}"),
        });
    }
    let mut environment_issues = Vec::new();
    if baseline.schema != current.schema {
        environment_issues.push(CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::SchemaMismatch,
            detail: format!(
                "baseline schema {} differs from current schema {}",
                baseline.schema, current.schema
            ),
        });
    }
    if baseline.profile != current.profile {
        environment_issues.push(CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::ProfileMismatch,
            detail: format!(
                "baseline profile {:?} differs from current profile {:?}",
                baseline.profile, current.profile
            ),
        });
    }
    if baseline.os != current.os {
        environment_issues.push(CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::OsMismatch,
            detail: format!(
                "baseline OS {:?} differs from current OS {:?}",
                baseline.os, current.os
            ),
        });
    }
    if baseline.cpu.trim().to_ascii_lowercase() != current.cpu.trim().to_ascii_lowercase() {
        environment_issues.push(CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::CpuMismatch,
            detail: format!(
                "baseline CPU {:?} differs from current CPU {:?}",
                baseline.cpu, current.cpu
            ),
        });
    }
    if baseline.threads != current.threads {
        environment_issues.push(CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::ThreadsMismatch,
            detail: format!(
                "baseline has {} threads, current has {} threads",
                baseline.threads, current.threads
            ),
        });
    }
    if !environment_issues.is_empty() {
        if approval.environment {
            report.approved.extend(environment_issues);
        } else {
            report.incompatible.extend(environment_issues);
        }
    }
    if baseline.fixture != current.fixture {
        let issue = CompatibilityIssue {
            scenario: None,
            kind: CompatibilityIssueKind::FixtureMismatch,
            detail: format!(
                "baseline fixture {:?} differs from current fixture {:?}",
                baseline.fixture, current.fixture
            ),
        };
        if approval.fixture {
            report.approved.push(issue);
        } else {
            report.incompatible.push(issue);
        }
    }

    let mut baseline_by_name: BTreeMap<&str, Vec<&ScenarioMeasurement>> = BTreeMap::new();
    for scenario in &baseline.scenarios {
        baseline_by_name
            .entry(scenario.name.as_str())
            .or_default()
            .push(scenario);
    }
    let mut current_by_name: BTreeMap<&str, Vec<&ScenarioMeasurement>> = BTreeMap::new();
    for scenario in &current.scenarios {
        current_by_name
            .entry(scenario.name.as_str())
            .or_default()
            .push(scenario);
    }
    for (name, scenarios) in &baseline_by_name {
        if scenarios.len() > 1 {
            report.incompatible.push(CompatibilityIssue {
                scenario: Some((*name).to_string()),
                kind: CompatibilityIssueKind::DuplicateBaseline,
                detail: format!("{} baseline records share this name", scenarios.len()),
            });
        }
    }
    for (name, scenarios) in &current_by_name {
        if scenarios.len() > 1 {
            report.incompatible.push(CompatibilityIssue {
                scenario: Some((*name).to_string()),
                kind: CompatibilityIssueKind::DuplicateCurrent,
                detail: format!("{} current records share this name", scenarios.len()),
            });
        }
    }

    for (name, previous) in &baseline_by_name {
        let Some(current_records) = current_by_name.get(name) else {
            report.missing_scenarios.push((*name).to_string());
            continue;
        };
        if previous.len() != 1 || current_records.len() != 1 {
            continue;
        }
        let previous = previous[0];
        let current = current_records[0];
        if previous.unit != current.unit {
            report.incompatible.push(CompatibilityIssue {
                scenario: Some((*name).to_string()),
                kind: CompatibilityIssueKind::UnitMismatch,
                detail: format!(
                    "baseline unit {:?} differs from current unit {:?}",
                    previous.unit, current.unit
                ),
            });
            continue;
        }
        let mut valid = true;
        if previous.samples < MIN_SAMPLES {
            report.inconclusive.push(InconclusiveIssue {
                scenario: Some((*name).to_string()),
                reason: format!(
                    "baseline has {} samples (minimum {MIN_SAMPLES})",
                    previous.samples
                ),
            });
            valid = false;
        }
        if current.samples < MIN_SAMPLES {
            report.inconclusive.push(InconclusiveIssue {
                scenario: Some((*name).to_string()),
                reason: format!(
                    "current has {} samples (minimum {MIN_SAMPLES})",
                    current.samples
                ),
            });
            valid = false;
        }
        if !valid_measurement(previous) {
            report.inconclusive.push(InconclusiveIssue {
                scenario: Some((*name).to_string()),
                reason: format!(
                    "invalid baseline p50/p95 ({}, {})",
                    previous.p50, previous.p95
                ),
            });
            valid = false;
        }
        if !valid_measurement(current) {
            report.inconclusive.push(InconclusiveIssue {
                scenario: Some((*name).to_string()),
                reason: format!("invalid current p50/p95 ({}, {})", current.p50, current.p95),
            });
            valid = false;
        }
        if !valid {
            continue;
        }
        report.matched_scenarios.push((*name).to_string());
        let limit = previous.p95 * (1.0 + max_percent / 100.0);
        if current.p95 > limit {
            report.regressions.push(Regression {
                scenario: (*name).to_string(),
                baseline_p95: previous.p95.round() as u64,
                current_p95: current.p95.round() as u64,
            });
        }
        if let (Some(baseline_bytes), Some(current_bytes)) = (previous.bytes, current.bytes) {
            let bytes_limit = baseline_bytes as f64 * (1.0 + max_bytes_percent / 100.0);
            if current_bytes as f64 > bytes_limit {
                report.byte_regressions.push(ByteRegression {
                    scenario: (*name).to_string(),
                    baseline_bytes,
                    current_bytes,
                });
            }
        }
    }
    for name in current_by_name.keys() {
        if !baseline_by_name.contains_key(name) {
            report.new_scenarios.push((*name).to_string());
        }
    }

    report.status = if !report.incompatible.is_empty()
        || !report.missing_scenarios.is_empty()
        || !report.regressions.is_empty()
        || !report.byte_regressions.is_empty()
    {
        ComparisonStatus::Fail
    } else if !report.inconclusive.is_empty() {
        ComparisonStatus::Inconclusive
    } else if !report.new_scenarios.is_empty() {
        ComparisonStatus::NeedsBaseline
    } else {
        ComparisonStatus::Pass
    };
    report
}

fn valid_measurement(scenario: &ScenarioMeasurement) -> bool {
    scenario.p50.is_finite()
        && scenario.p95.is_finite()
        && scenario.p50 >= 0.0
        && scenario.p95 > 0.0
        && scenario.p50 <= scenario.p95
}

pub fn write_artifact(path: &Path, artifact: &BenchmarkArtifact) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(artifact).map_err(io::Error::other)?;
    std::fs::write(path, json)
}

pub fn read_artifact(path: &Path) -> io::Result<BenchmarkArtifact> {
    let text = std::fs::read_to_string(path)?;
    let artifact: BenchmarkArtifact = serde_json::from_str(&text).map_err(io::Error::other)?;
    if artifact.schema != ARTIFACT_SCHEMA {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported benchmark artifact schema {}", artifact.schema),
        ));
    }
    Ok(artifact)
}
