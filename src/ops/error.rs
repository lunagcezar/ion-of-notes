//! Contextual errors for backup and restore operations (spec-394).

use std::error::Error;
use std::fmt;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationKind {
    Backup,
    Restore,
    BackupWorkspace,
    RestoreWorkspace,
    RestoreDrill,
}

impl fmt::Display for OperationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backup => f.write_str("backup"),
            Self::Restore => f.write_str("restore"),
            Self::BackupWorkspace => f.write_str("workspace backup"),
            Self::RestoreWorkspace => f.write_str("workspace restore"),
            Self::RestoreDrill => f.write_str("restore drill"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsPhase {
    SourceCheck,
    DestinationCheck,
    Staging,
    Snapshot,
    Verification,
    UploadCopy,
    Manifest,
    Publication,
}

impl fmt::Display for OpsPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SourceCheck => "source check",
            Self::DestinationCheck => "destination check",
            Self::Staging => "staging",
            Self::Snapshot => "database snapshot",
            Self::Verification => "verification",
            Self::UploadCopy => "upload copy",
            Self::Manifest => "manifest",
            Self::Publication => "publication",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsErrorKind {
    MissingSource,
    ExistingTarget,
    InvalidInput,
    InvalidDatabase,
    UnsupportedSchema,
    UnsupportedFormat,
    MissingContent,
    IntegrityMismatch,
    StagingFailed,
    PublicationFailed,
    PersistenceFailed,
}

/// One operation failure with the phase, category and underlying I/O error.
pub struct OpsError {
    operation: OperationKind,
    phase: OpsPhase,
    kind: OpsErrorKind,
    detail: String,
    io_kind: io::ErrorKind,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl OpsError {
    pub(crate) fn new(
        operation: OperationKind,
        phase: OpsPhase,
        kind: OpsErrorKind,
        io_kind: io::ErrorKind,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            operation,
            phase,
            kind,
            detail: detail.into(),
            io_kind,
            source: None,
        }
    }

    pub(crate) fn from_io(
        operation: OperationKind,
        phase: OpsPhase,
        kind: OpsErrorKind,
        context: &str,
        error: io::Error,
    ) -> Self {
        Self {
            operation,
            phase,
            kind,
            detail: format!("{context}: {error}"),
            io_kind: error.kind(),
            source: Some(Box::new(error)),
        }
    }

    /// Compatibility projection for existing I/O-oriented callers.
    pub fn kind(&self) -> io::ErrorKind {
        self.io_kind
    }

    pub fn operation(&self) -> OperationKind {
        self.operation
    }

    pub fn phase(&self) -> OpsPhase {
        self.phase
    }

    pub fn ops_kind(&self) -> OpsErrorKind {
        self.kind
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl fmt::Display for OpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} failed during {}: {}",
            self.operation, self.phase, self.detail
        )
    }
}

impl fmt::Debug for OpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpsError")
            .field("operation", &self.operation)
            .field("phase", &self.phase)
            .field("kind", &self.kind)
            .field("detail", &self.detail)
            .field("io_kind", &self.io_kind)
            .finish()
    }
}

impl Error for OpsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| source.as_ref() as &(dyn Error + 'static))
    }
}
