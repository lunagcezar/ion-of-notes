//! Supported deployment modes and their required coordination guarantees.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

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
    MultiNodeRequiresRedis,
    SingleNodeRequiresSqliteOrPostgres,
    SingleNodeRequiresDatabaseChoice,
    LocalRequiresLocalBackends,
    MultiNodeWiringUnavailable,
    ConflictingDatabaseSelection,
    DatabaseFeatureUnavailable(DatabaseBackend),
    RedisFeatureUnavailable,
    PostgresUrlMissing,
    LocalRejectsExternalOverrides,
    LocalSqliteRequiresDatabase,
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
            Self::MultiNodeRequiresRedis => f.write_str(
                "multi-node mode requires ION_OF_NOTES_REDIS_URL for shared rate limiting",
            ),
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
            Self::ConflictingDatabaseSelection => f.write_str(
                "conflicting database selection: --database and the configured backend disagree",
            ),
            Self::DatabaseFeatureUnavailable(backend) => write!(
                f,
                "the selected database adapter ({backend:?}) is not compiled into this binary; rebuild with the matching feature"
            ),
            Self::RedisFeatureUnavailable => {
                f.write_str("ION_OF_NOTES_REDIS_URL requires a binary built with the redis feature")
            }
            Self::PostgresUrlMissing => {
                f.write_str("PostgreSQL backend requires ION_OF_NOTES_POSTGRES_URL")
            }
            Self::LocalRejectsExternalOverrides => {
                f.write_str("local desktop mode rejects PostgreSQL/Redis overrides")
            }
            Self::LocalSqliteRequiresDatabase => {
                f.write_str("local desktop SQLite backend requires --database")
            }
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

/// Compiled adapter support and runtime coordination availability used by the
/// pure backend resolver. Tests construct this directly to simulate builds
/// with optional features disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeFeatures {
    pub postgres: bool,
    pub redis: bool,
    pub cluster_wired: bool,
}

impl RuntimeFeatures {
    /// Feature support compiled into this binary.
    pub fn compiled(cluster_wired: bool) -> Self {
        Self {
            postgres: cfg!(feature = "postgres"),
            redis: cfg!(feature = "redis"),
            cluster_wired,
        }
    }
}

/// Concrete database adapter selected at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeDatabase {
    JsonFiles,
    Sqlite,
    Postgres(String),
}

/// Validated adapter selection consumed by `app::serve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeBackend {
    pub database: RuntimeDatabase,
    pub redis_url: Option<String>,
    /// Optional shared filesystem path for upload bodies in multi-node mode.
    /// When absent the PostgreSQL shared content adapter stores the bodies.
    pub shared_content_dir: Option<std::path::PathBuf>,
}

fn env_value<'a>(vars: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    vars.get(key)
        .map(|value| value.trim())
        .filter(|v| !v.is_empty())
}

/// Resolve the startup adapters from the optional deployment configuration,
/// compiled feature support, the `--database` argument and environment URLs.
///
/// Ambient URLs never silently override the declared backend, and a backend
/// whose feature was not compiled fails closed before any listener starts.
pub fn resolve_runtime_backend(
    config: Option<&DeploymentConfig>,
    features: RuntimeFeatures,
    database_arg: Option<&Path>,
    vars: &BTreeMap<String, String>,
) -> Result<RuntimeBackend, Vec<DeploymentError>> {
    let postgres_url = env_value(vars, "ION_OF_NOTES_POSTGRES_URL").map(str::to_string);
    let redis_url = env_value(vars, "ION_OF_NOTES_REDIS_URL").map(str::to_string);
    let shared_content_dir =
        env_value(vars, "ION_OF_NOTES_SHARED_CONTENT_DIR").map(std::path::PathBuf::from);
    let mut errors = Vec::new();

    if let Some(config) = config {
        if let Err(mut static_errors) = validate_deployment(config) {
            errors.append(&mut static_errors);
        }
        match config.mode {
            DeploymentMode::LocalDesktop => {
                if postgres_url.is_some() || redis_url.is_some() {
                    errors.push(DeploymentError::LocalRejectsExternalOverrides);
                }
                // When local-desktop mode comes from the environment without an
                // explicit backend, keep the historical local selection: JSON
                // by default, SQLite when --database is supplied. An explicit
                // backend declaration (config or env) must match exactly.
                let local_default = config.database == DatabaseBackend::JsonFiles
                    && env_value(vars, "ION_OF_NOTES_DEPLOYMENT_MODE")
                        .and_then(DeploymentMode::parse)
                        == Some(DeploymentMode::LocalDesktop)
                    && env_value(vars, "ION_OF_NOTES_DATABASE_BACKEND").is_none();
                if config.database == DatabaseBackend::Postgres {
                    errors.push(DeploymentError::ConflictingDatabaseSelection);
                } else if !local_default {
                    match config.database {
                        DatabaseBackend::Sqlite if database_arg.is_none() => {
                            errors.push(DeploymentError::LocalSqliteRequiresDatabase);
                        }
                        DatabaseBackend::JsonFiles if database_arg.is_some() => {
                            errors.push(DeploymentError::ConflictingDatabaseSelection);
                        }
                        _ => {}
                    }
                }
                if errors.is_empty() {
                    let database = if local_default {
                        if database_arg.is_some() {
                            RuntimeDatabase::Sqlite
                        } else {
                            RuntimeDatabase::JsonFiles
                        }
                    } else {
                        match config.database {
                            DatabaseBackend::Sqlite => RuntimeDatabase::Sqlite,
                            DatabaseBackend::JsonFiles => RuntimeDatabase::JsonFiles,
                            DatabaseBackend::Postgres => unreachable!(),
                        }
                    };
                    return Ok(RuntimeBackend {
                        database,
                        redis_url: None,
                        shared_content_dir: None,
                    });
                }
                return Err(errors);
            }
            DeploymentMode::SingleNodeSelfHosted => {
                match config.database {
                    DatabaseBackend::Postgres => {
                        if database_arg.is_some() {
                            errors.push(DeploymentError::ConflictingDatabaseSelection);
                        }
                        if !features.postgres {
                            errors.push(DeploymentError::DatabaseFeatureUnavailable(
                                DatabaseBackend::Postgres,
                            ));
                        }
                        if postgres_url.is_none() {
                            errors.push(DeploymentError::PostgresUrlMissing);
                        }
                    }
                    DatabaseBackend::Sqlite => {
                        if postgres_url.is_some() {
                            errors.push(DeploymentError::ConflictingDatabaseSelection);
                        }
                        if database_arg.is_none() {
                            errors.push(DeploymentError::SingleNodeRequiresDatabaseChoice);
                        }
                    }
                    DatabaseBackend::JsonFiles => {
                        errors.push(DeploymentError::SingleNodeRequiresSqliteOrPostgres);
                    }
                }
                if redis_url.is_some() && !features.redis {
                    errors.push(DeploymentError::RedisFeatureUnavailable);
                }
            }
            DeploymentMode::MultiNodeSelfHosted => {
                if !features.cluster_wired {
                    errors.push(DeploymentError::MultiNodeWiringUnavailable);
                }
                if database_arg.is_some() {
                    errors.push(DeploymentError::ConflictingDatabaseSelection);
                }
                if !features.postgres {
                    errors.push(DeploymentError::DatabaseFeatureUnavailable(
                        DatabaseBackend::Postgres,
                    ));
                }
                if postgres_url.is_none() {
                    errors.push(DeploymentError::PostgresUrlMissing);
                }
                if redis_url.is_none() {
                    errors.push(DeploymentError::MultiNodeRequiresRedis);
                } else if !features.redis {
                    errors.push(DeploymentError::RedisFeatureUnavailable);
                }
            }
        }
        if errors.is_empty() {
            let database = match config.database {
                DatabaseBackend::Sqlite => RuntimeDatabase::Sqlite,
                DatabaseBackend::Postgres => {
                    RuntimeDatabase::Postgres(postgres_url.unwrap_or_default())
                }
                DatabaseBackend::JsonFiles => RuntimeDatabase::JsonFiles,
            };
            return Ok(RuntimeBackend {
                database,
                redis_url,
                shared_content_dir: if config.mode == DeploymentMode::MultiNodeSelfHosted {
                    shared_content_dir
                } else {
                    None
                },
            });
        }
        return Err(errors);
    }

    // Legacy startup without ION_OF_NOTES_DEPLOYMENT_MODE: no override keeps
    // the historical JSON/SQLite selection; explicit URLs still require the
    // matching compiled adapter and cannot conflict with --database.
    if database_arg.is_some() && postgres_url.is_some() {
        errors.push(DeploymentError::ConflictingDatabaseSelection);
    }
    if postgres_url.is_some() && !features.postgres {
        errors.push(DeploymentError::DatabaseFeatureUnavailable(
            DatabaseBackend::Postgres,
        ));
    }
    if redis_url.is_some() && !features.redis {
        errors.push(DeploymentError::RedisFeatureUnavailable);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let database = match (database_arg, postgres_url) {
        (_, Some(url)) => RuntimeDatabase::Postgres(url),
        (Some(_), None) => RuntimeDatabase::Sqlite,
        (None, None) => RuntimeDatabase::JsonFiles,
    };
    Ok(RuntimeBackend {
        database,
        redis_url,
        shared_content_dir: None,
    })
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
    let default_database = if mode == DeploymentMode::LocalDesktop {
        "json"
    } else {
        "sqlite"
    };
    let database = match get("ION_OF_NOTES_DATABASE_BACKEND").unwrap_or(default_database) {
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
