//! Restic restore drills with status and Prometheus metrics (spec 603).

use super::{
    OperationKind, OpsError, OpsErrorKind, OpsPhase, restore_workspace, sync_directory,
    verify_backup_inner,
};
use crate::model::{UploadStatus, now_iso};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// Configuration for one Restic restore-drill run.
#[derive(Debug, Clone)]
pub struct ResticDrillConfig {
    pub repository: String,
    pub password_file: PathBuf,
    pub snapshot: Option<String>,
    pub snapshot_offset: usize,
    pub restic_binary: PathBuf,
    pub ssh_command: Option<String>,
    pub status_file: Option<PathBuf>,
    pub metrics_file: Option<PathBuf>,
    pub temp_root: Option<PathBuf>,
}

/// Observable result of a restore drill (success or failure).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreDrillReport {
    pub success: bool,
    pub snapshot_id: String,
    pub schema_version: u32,
    pub workspace_revision: u64,
    pub uploads: usize,
    pub duration_ms: u64,
    pub completed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ResticDrillConfig {
    /// Build the drill configuration from the documented environment keys.
    pub fn from_env() -> Result<Self, OpsError> {
        let repository = required_env("RESTIC_REPOSITORY")?;
        let password_file = PathBuf::from(required_env("RESTIC_PASSWORD_FILE")?);
        let password = fs::read_to_string(&password_file).map_err(|error| {
            error_for(
                OpsErrorKind::InvalidInput,
                OpsPhase::SourceCheck,
                "read RESTIC_PASSWORD_FILE",
                error,
            )
        })?;
        if password.trim().is_empty() {
            return Err(OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::SourceCheck,
                OpsErrorKind::InvalidInput,
                io::ErrorKind::InvalidInput,
                "RESTIC_PASSWORD_FILE is empty",
            ));
        }
        let offset = match std::env::var("ION_OF_NOTES_RESTORE_DRILL_OFFSET") {
            Ok(value) if !value.trim().is_empty() => {
                value.trim().parse::<usize>().map_err(|_| {
                    OpsError::new(
                        OperationKind::RestoreDrill,
                        OpsPhase::SourceCheck,
                        OpsErrorKind::InvalidInput,
                        io::ErrorKind::InvalidInput,
                        "ION_OF_NOTES_RESTORE_DRILL_OFFSET must be a non-negative integer",
                    )
                })?
            }
            _ => 0,
        };
        let restic_binary = std::env::var("ION_OF_NOTES_RESTIC_BIN")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("restic"));
        let snapshot = std::env::var("ION_OF_NOTES_RESTIC_SNAPSHOT")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(|value| value.trim().to_string());
        let ssh_command = std::env::var("ION_OF_NOTES_RESTIC_SSH_COMMAND")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let status_file = std::env::var("ION_OF_NOTES_BACKUP_STATUS_FILE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        let metrics_file = std::env::var("ION_OF_NOTES_BACKUP_METRICS_FILE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        let temp_root = std::env::var("ION_OF_NOTES_RESTORE_DRILL_TMP")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        Ok(Self {
            repository,
            password_file,
            snapshot,
            snapshot_offset: offset,
            restic_binary,
            ssh_command,
            status_file,
            metrics_file,
            temp_root,
        })
    }
}

/// Run one restore drill, write configured status/metrics and return the report
/// or the contextual failure.
pub fn run_restic_restore_drill(
    config: &ResticDrillConfig,
) -> Result<RestoreDrillReport, OpsError> {
    let started = Instant::now();
    let completed_at = now_iso();
    let completed_timestamp = jiff::Timestamp::now().as_second();
    let mut selected_snapshot = String::new();
    let result = drill_inner(config, &mut selected_snapshot);
    let duration_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let report = match &result {
        Ok((schema_version, workspace_revision, uploads)) => RestoreDrillReport {
            success: true,
            snapshot_id: selected_snapshot.clone(),
            schema_version: *schema_version,
            workspace_revision: *workspace_revision,
            uploads: *uploads,
            duration_ms,
            completed_at,
            error: None,
        },
        Err(error) => RestoreDrillReport {
            success: false,
            snapshot_id: selected_snapshot.clone(),
            schema_version: 0,
            workspace_revision: 0,
            uploads: 0,
            duration_ms,
            completed_at,
            error: Some(error.to_string()),
        },
    };
    let write_result = write_drill_outputs(config, &report, completed_timestamp);
    match result {
        Ok(_) => {
            write_result.map_err(|error| {
                error_for(
                    OpsErrorKind::PersistenceFailed,
                    OpsPhase::Publication,
                    "write restore drill status/metrics",
                    error,
                )
            })?;
            Ok(report)
        }
        Err(error) => Err(error),
    }
}

fn drill_inner(
    config: &ResticDrillConfig,
    selected_snapshot: &mut String,
) -> Result<(u32, u64, usize), OpsError> {
    let tag = std::env::var("ION_OF_NOTES_BACKUP_TAG")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "ion-of-notes".to_string());
    if tag.chars().any(char::is_whitespace) {
        return Err(OpsError::new(
            OperationKind::RestoreDrill,
            OpsPhase::SourceCheck,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidInput,
            "ION_OF_NOTES_BACKUP_TAG must not contain whitespace",
        ));
    }
    let snapshots_output = run_restic(
        config,
        &[
            "snapshots".to_string(),
            "--json".to_string(),
            "--tag".to_string(),
            tag,
        ],
        OpsPhase::SourceCheck,
    )?;
    let snapshots = parse_snapshots(&snapshots_output)?;
    let snapshot_id = select_snapshot(config, &snapshots)?;
    *selected_snapshot = snapshot_id.clone();

    let temp = TempDirectory::create(config.temp_root.as_deref())?;
    let restore_target = temp.path.join("restic-restore");
    fs::create_dir_all(&restore_target).map_err(|error| {
        error_for(
            OpsErrorKind::StagingFailed,
            OpsPhase::Staging,
            "create temporary Restic restore target",
            error,
        )
    })?;
    let target = restore_target.to_str().ok_or_else(|| {
        OpsError::new(
            OperationKind::RestoreDrill,
            OpsPhase::Staging,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidInput,
            "restore drill temporary path is not UTF-8",
        )
    })?;
    let _ = run_restic(
        config,
        &[
            "restore".to_string(),
            snapshot_id,
            "--target".to_string(),
            target.to_string(),
        ],
        OpsPhase::SourceCheck,
    )?;
    let bundles = find_bundles(&restore_target)?;
    let bundle = match bundles.as_slice() {
        [bundle] => bundle,
        [] => {
            return Err(OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::Verification,
                OpsErrorKind::MissingContent,
                io::ErrorKind::NotFound,
                "restored snapshot contains no workspace bundle (COMMITTED + manifest.json)",
            ));
        }
        _ => {
            return Err(OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::Verification,
                OpsErrorKind::InvalidInput,
                io::ErrorKind::InvalidData,
                "restored snapshot contains more than one workspace bundle",
            ));
        }
    };
    let verified = temp.path.join("verified-restore");
    restore_workspace(bundle, &verified)?;
    let database = verified.join("database.sqlite3");
    let snapshot = verify_backup_inner(
        &database,
        OperationKind::RestoreDrill,
        OpsPhase::Verification,
    )?;
    let upload_count = snapshot
        .uploads
        .iter()
        .filter(|upload| upload.status == UploadStatus::Uploaded)
        .count();
    Ok((
        snapshot.schema_version,
        snapshot.workspace_revision,
        upload_count,
    ))
}

fn required_env(key: &str) -> Result<String, OpsError> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::SourceCheck,
                OpsErrorKind::InvalidInput,
                io::ErrorKind::NotFound,
                format!("{key} is required"),
            )
        })
}

fn run_restic(
    config: &ResticDrillConfig,
    args: &[String],
    phase: OpsPhase,
) -> Result<Vec<u8>, OpsError> {
    let mut command = Command::new(&config.restic_binary);
    if let Some(ssh) = config.ssh_command.as_deref() {
        command.arg("-o").arg(format!("sftp.command={ssh}"));
    }
    command.args(args);
    command.env("RESTIC_REPOSITORY", &config.repository);
    command.env("RESTIC_PASSWORD_FILE", &config.password_file);
    let output = command
        .output()
        .map_err(|error| error_for(OpsErrorKind::PersistenceFailed, phase, "run restic", error))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        let stderr = if stderr.len() > 1000 {
            &stderr[..1000]
        } else {
            stderr
        };
        let code = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "signal".to_string());
        return Err(OpsError::new(
            OperationKind::RestoreDrill,
            phase,
            OpsErrorKind::PersistenceFailed,
            io::ErrorKind::Other,
            format!("restic {} failed (status {code}): {stderr}", args.join(" ")),
        ));
    }
    Ok(output.stdout)
}

#[derive(Debug, Clone)]
struct SnapshotEntry {
    id: String,
    time: String,
}

fn parse_snapshots(bytes: &[u8]) -> Result<Vec<SnapshotEntry>, OpsError> {
    let values: Vec<serde_json::Value> = serde_json::from_slice(bytes).map_err(|error| {
        OpsError::new(
            OperationKind::RestoreDrill,
            OpsPhase::Verification,
            OpsErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            format!("invalid restic snapshots JSON: {error}"),
        )
    })?;
    let mut snapshots = Vec::with_capacity(values.len());
    for value in values {
        let id = value
            .get("id")
            .and_then(|id| id.as_str())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                OpsError::new(
                    OperationKind::RestoreDrill,
                    OpsPhase::Verification,
                    OpsErrorKind::InvalidInput,
                    io::ErrorKind::InvalidData,
                    "restic snapshot is missing id",
                )
            })?;
        let time = value
            .get("time")
            .and_then(|time| time.as_str())
            .unwrap_or("")
            .to_string();
        snapshots.push(SnapshotEntry {
            id: id.to_string(),
            time,
        });
    }
    Ok(snapshots)
}

fn select_snapshot(
    config: &ResticDrillConfig,
    snapshots: &[SnapshotEntry],
) -> Result<String, OpsError> {
    let mut sorted = snapshots.to_vec();
    sorted.sort_by(|left, right| {
        right
            .time
            .cmp(&left.time)
            .then_with(|| right.id.cmp(&left.id))
    });
    if let Some(requested) = config.snapshot.as_deref() {
        let matches: Vec<&SnapshotEntry> = sorted
            .iter()
            .filter(|snapshot| snapshot.id == requested || snapshot.id.starts_with(requested))
            .collect();
        return match matches.as_slice() {
            [snapshot] => Ok(snapshot.id.clone()),
            [] => Err(OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::SourceCheck,
                OpsErrorKind::MissingSource,
                io::ErrorKind::NotFound,
                format!("restic snapshot {requested} was not found"),
            )),
            _ => Err(OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::SourceCheck,
                OpsErrorKind::InvalidInput,
                io::ErrorKind::InvalidInput,
                format!("restic snapshot prefix {requested} is ambiguous"),
            )),
        };
    }
    sorted
        .get(config.snapshot_offset)
        .map(|snapshot| snapshot.id.clone())
        .ok_or_else(|| {
            OpsError::new(
                OperationKind::RestoreDrill,
                OpsPhase::SourceCheck,
                OpsErrorKind::MissingSource,
                io::ErrorKind::NotFound,
                format!(
                    "no restic snapshot at offset {} (found {})",
                    config.snapshot_offset,
                    sorted.len()
                ),
            )
        })
}

fn find_bundles(root: &Path) -> Result<Vec<PathBuf>, OpsError> {
    let mut found = Vec::new();
    collect_bundles(root, 0, &mut found)?;
    Ok(found)
}

fn collect_bundles(
    directory: &Path,
    depth: usize,
    found: &mut Vec<PathBuf>,
) -> Result<(), OpsError> {
    if depth > 16 {
        return Ok(());
    }
    if directory.join("COMMITTED").is_file()
        && directory.join("manifest.json").is_file()
        && directory.join("database.sqlite3").is_file()
    {
        found.push(directory.to_path_buf());
        return Ok(());
    }
    let entries = fs::read_dir(directory).map_err(|error| {
        error_for(
            OpsErrorKind::InvalidInput,
            OpsPhase::Verification,
            "read temporary restore directory",
            error,
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            error_for(
                OpsErrorKind::InvalidInput,
                OpsPhase::Verification,
                "read temporary restore entry",
                error,
            )
        })?;
        let file_type = entry.file_type().map_err(|error| {
            error_for(
                OpsErrorKind::InvalidInput,
                OpsPhase::Verification,
                "inspect temporary restore entry",
                error,
            )
        })?;
        if file_type.is_dir() {
            collect_bundles(&entry.path(), depth + 1, found)?;
        }
    }
    Ok(())
}

struct TempDirectory {
    path: PathBuf,
}

impl TempDirectory {
    fn create(root: Option<&Path>) -> Result<Self, OpsError> {
        let base = root
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        fs::create_dir_all(&base).map_err(|error| {
            error_for(
                OpsErrorKind::StagingFailed,
                OpsPhase::Staging,
                "create restore drill temporary root",
                error,
            )
        })?;
        let path = base.join(format!("ion-restore-drill-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).map_err(|error| {
            error_for(
                OpsErrorKind::StagingFailed,
                OpsPhase::Staging,
                "create restore drill temporary directory",
                error,
            )
        })?;
        restrict_private_directory(&path).map_err(|error| {
            error_for(
                OpsErrorKind::StagingFailed,
                OpsPhase::Staging,
                "restrict restore drill temporary directory",
                error,
            )
        })?;
        Ok(Self { path })
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_drill_outputs(
    config: &ResticDrillConfig,
    report: &RestoreDrillReport,
    completed_timestamp: i64,
) -> io::Result<()> {
    if let Some(path) = &config.status_file {
        let json = serde_json::to_vec_pretty(report)
            .map_err(|error| io::Error::other(format!("serialize drill status: {error}")))?;
        write_private_file(path, &json)?;
    }
    if let Some(path) = &config.metrics_file {
        let success = u8::from(report.success);
        let duration_seconds = report.duration_ms as f64 / 1000.0;
        let metrics = format!(
            "# HELP ion_of_notes_backup_restore_drill_success Whether the last restore drill succeeded.\n\
             # TYPE ion_of_notes_backup_restore_drill_success gauge\n\
             ion_of_notes_backup_restore_drill_success {success}\n\
             # HELP ion_of_notes_backup_restore_drill_duration_seconds Duration of the last restore drill.\n\
             # TYPE ion_of_notes_backup_restore_drill_duration_seconds gauge\n\
             ion_of_notes_backup_restore_drill_duration_seconds {duration_seconds:.3}\n\
             # HELP ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds Unix timestamp of the last restore drill.\n\
             # TYPE ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds gauge\n\
             ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds {completed_timestamp}\n"
        );
        write_private_file(path, metrics.as_bytes())?;
    }
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "restore-drill".to_string());
    let temporary = path.with_file_name(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    if let Err(error) = fs::rename(&temporary, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&temporary, path)?;
        } else {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        sync_directory(parent)?;
    }
    Ok(())
}

fn restrict_private_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    crate::remote::windows_acl::restrict_to_current_user(path)?;
    let _ = path;
    Ok(())
}

fn error_for(kind: OpsErrorKind, phase: OpsPhase, context: &str, error: io::Error) -> OpsError {
    OpsError::from_io(OperationKind::RestoreDrill, phase, kind, context, error)
}
