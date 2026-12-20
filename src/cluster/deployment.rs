//! Supported deployment modes and their required coordination guarantees.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeploymentMode {
    LocalDesktop,
    SingleNodeSelfHosted,
    MultiNodeSelfHosted,
}

impl DeploymentMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "local-desktop" | "local" | "desktop" => Some(Self::LocalDesktop),
            "single-node-self-hosted" | "single-node" => Some(Self::SingleNodeSelfHosted),
            "multi-node-self-hosted" | "multi-node" => Some(Self::MultiNodeSelfHosted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DatabaseBackend {
    JsonFiles,
    Sqlite,
    Postgres,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaBackend {
    LocalFiles,
    SharedObjectStore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RealtimeBackend {
    InProcess,
    Shared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkerBackend {
    InProcess,
    Shared,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentConfig {
    pub mode: DeploymentMode,
    pub database: DatabaseBackend,
    pub media: MediaBackend,
    pub realtime: RealtimeBackend,
    pub workers: WorkerBackend,
    pub node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeploymentError {
    UnknownMode(String),
    UnknownValue { key: &'static str, value: String },
    MissingNodeId,
    EmptyNodeId,
    MultiNodeRequiresPostgres,
    MultiNodeRequiresSharedMedia,
    MultiNodeRequiresSharedRealtime,
    MultiNodeRequiresSharedWorkers,
    SingleNodeRequiresSqliteOrPostgres,
    SingleNodeRequiresDatabaseChoice,
    LocalRequiresLocalBackends,
    MultiNodeWiringUnavailable,
}

impl fmt::Display for DeploymentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownMode(value) => write!(f, "unknown deployment mode: {value}"),
            Self::UnknownValue { key, value } => write!(f, "unknown {key}: {value}"),
            Self::MissingNodeId => f.write_str("multi-node mode requires ION_OF_NOTES_NODE_ID"),
            Self::EmptyNodeId => f.write_str("ION_OF_NOTES_NODE_ID must not be empty"),
            Self::MultiNodeRequiresPostgres => {
                f.write_str("multi-node mode requires PostgreSQL as the authoritative store")
            }
            Self::MultiNodeRequiresSharedMedia => {
                f.write_str("multi-node mode requires shared content storage")
            }
            Self::MultiNodeRequiresSharedRealtime => {
                f.write_str("multi-node mode requires shared realtime distribution")
            }
            Self::MultiNodeRequiresSharedWorkers => {
                f.write_str("multi-node mode requires shared worker ownership")
            }
            Self::SingleNodeRequiresSqliteOrPostgres => {
                f.write_str("single-node self-hosted mode requires SQLite or PostgreSQL")
            }
            Self::LocalRequiresLocalBackends => {
                f.write_str("local desktop mode requires local storage and in-process coordination")
            }
            Self::SingleNodeRequiresDatabaseChoice => {
                f.write_str("single-node self-hosted mode requires --database or ION_OF_NOTES_POSTGRES_URL")
            }
            Self::MultiNodeWiringUnavailable => f.write_str(
                "multi-node mode requires explicit shared cluster wiring (WorkspaceServer::attach_cluster)",
            ),
        }
    }
}

impl std::error::Error for DeploymentError {}

/// Validate that a configuration can actually satisfy the selected mode.
pub fn validate_deployment(config: &DeploymentConfig) -> Result<(), Vec<DeploymentError>> {
    let mut errors = Vec::new();
    if let Some(node_id) = &config.node_id
        && node_id.trim().is_empty()
    {
        errors.push(DeploymentError::EmptyNodeId);
    }
    match config.mode {
        DeploymentMode::LocalDesktop => {
            if config.media != MediaBackend::LocalFiles
                || config.realtime != RealtimeBackend::InProcess
                || config.workers != WorkerBackend::InProcess
                || config.database == DatabaseBackend::Postgres
            {
                errors.push(DeploymentError::LocalRequiresLocalBackends);
            }
        }
        DeploymentMode::SingleNodeSelfHosted => {
            if config.database == DatabaseBackend::JsonFiles {
                errors.push(DeploymentError::SingleNodeRequiresSqliteOrPostgres);
            }
        }
        DeploymentMode::MultiNodeSelfHosted => {
            if config
                .node_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
            {
                errors.push(DeploymentError::MissingNodeId);
            }
            if config.database != DatabaseBackend::Postgres {
                errors.push(DeploymentError::MultiNodeRequiresPostgres);
            }
            if config.media != MediaBackend::SharedObjectStore {
                errors.push(DeploymentError::MultiNodeRequiresSharedMedia);
            }
            if config.realtime != RealtimeBackend::Shared {
                errors.push(DeploymentError::MultiNodeRequiresSharedRealtime);
            }
            if config.workers != WorkerBackend::Shared {
                errors.push(DeploymentError::MultiNodeRequiresSharedWorkers);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Runtime startup prerequisites in addition to the static mode table.
pub fn validate_runtime_prerequisites(
    config: &DeploymentConfig,
    has_database_choice: bool,
    cluster_wired: bool,
) -> Result<(), DeploymentError> {
    match config.mode {
        DeploymentMode::SingleNodeSelfHosted if !has_database_choice => {
            Err(DeploymentError::SingleNodeRequiresDatabaseChoice)
        }
        DeploymentMode::MultiNodeSelfHosted if !cluster_wired => {
            Err(DeploymentError::MultiNodeWiringUnavailable)
        }
        _ => Ok(()),
    }
}

/// Read an optional deployment configuration from environment-style variables.
/// Without `ION_OF_NOTES_DEPLOYMENT_MODE` the historical single-process
/// startup behavior is kept unchanged.
pub fn deployment_from_env(
    vars: &BTreeMap<String, String>,
) -> Result<Option<DeploymentConfig>, Vec<DeploymentError>> {
    let get = |key: &str| {
        vars.get(key)
            .map(|value| value.trim())
            .filter(|v| !v.is_empty())
    };
    let Some(mode_text) = get("ION_OF_NOTES_DEPLOYMENT_MODE") else {
        return Ok(None);
    };
    let Some(mode) = DeploymentMode::parse(mode_text) else {
        return Err(vec![DeploymentError::UnknownMode(mode_text.to_string())]);
    };
    let database = match get("ION_OF_NOTES_DATABASE_BACKEND").unwrap_or("sqlite") {
        "json" | "json-files" => DatabaseBackend::JsonFiles,
        "sqlite" => DatabaseBackend::Sqlite,
        "postgres" | "postgresql" => DatabaseBackend::Postgres,
        other => {
            return Err(vec![DeploymentError::UnknownValue {
                key: "ION_OF_NOTES_DATABASE_BACKEND",
                value: other.to_string(),
            }]);
        }
    };
    let media = match get("ION_OF_NOTES_MEDIA_BACKEND").unwrap_or_else(|| {
        if mode == DeploymentMode::MultiNodeSelfHosted {
            "shared"
        } else {
            "local"
        }
    }) {
        "local" | "local-files" => MediaBackend::LocalFiles,
        "shared" | "shared-object-store" => MediaBackend::SharedObjectStore,
        other => {
            return Err(vec![DeploymentError::UnknownValue {
                key: "ION_OF_NOTES_MEDIA_BACKEND",
                value: other.to_string(),
            }]);
        }
    };
    let realtime = match get("ION_OF_NOTES_REALTIME_BACKEND").unwrap_or_else(|| {
        if mode == DeploymentMode::MultiNodeSelfHosted {
            "shared"
        } else {
            "in-process"
        }
    }) {
        "in-process" | "inprocess" => RealtimeBackend::InProcess,
        "shared" => RealtimeBackend::Shared,
        other => {
            return Err(vec![DeploymentError::UnknownValue {
                key: "ION_OF_NOTES_REALTIME_BACKEND",
                value: other.to_string(),
            }]);
        }
    };
    let workers = match get("ION_OF_NOTES_WORKER_BACKEND").unwrap_or_else(|| {
        if mode == DeploymentMode::MultiNodeSelfHosted {
            "shared"
        } else {
            "in-process"
        }
    }) {
        "in-process" | "inprocess" => WorkerBackend::InProcess,
        "shared" => WorkerBackend::Shared,
        other => {
            return Err(vec![DeploymentError::UnknownValue {
                key: "ION_OF_NOTES_WORKER_BACKEND",
                value: other.to_string(),
            }]);
        }
    };
    let config = DeploymentConfig {
        mode,
        database,
        media,
        realtime,
        workers,
        node_id: get("ION_OF_NOTES_NODE_ID").map(str::to_string),
    };
    validate_deployment(&config)?;
    Ok(Some(config))
}
