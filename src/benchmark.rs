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

/// Describe the host CPU without requiring a native system-information crate.
pub fn cpu_model() -> String {
    if let Ok(value) = std::env::var("PROCESSOR_IDENTIFIER") {
        if !value.trim().is_empty() {
            return value;
        }
    }
    if let Ok(value) = std::env::var("HOST_CPU") {
        if !value.trim().is_empty() {
            return value;
        }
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regression {
    pub scenario: String,
    pub baseline_p95: u64,
    pub current_p95: u64,
}

/// Compare matching scenarios and return p95 regressions above `max_percent`.
pub fn compare_artifacts(
    baseline: &BenchmarkArtifact,
    current: &BenchmarkArtifact,
    max_percent: f64,
) -> Vec<Regression> {
    let mut regressions = Vec::new();
    for scenario in &current.scenarios {
        let Some(previous) = baseline
            .scenarios
            .iter()
            .find(|candidate| candidate.name == scenario.name && candidate.unit == scenario.unit)
        else {
            continue;
        };
        if previous.p95 <= 0.0 {
            continue;
        }
        let limit = previous.p95 * (1.0 + max_percent / 100.0);
        if scenario.p95 > limit {
            regressions.push(Regression {
                scenario: scenario.name.clone(),
                baseline_p95: previous.p95.round() as u64,
                current_p95: scenario.p95.round() as u64,
            });
        }
    }
    regressions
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
