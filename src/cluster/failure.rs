//! Cluster failure phases and their underlying causes.

use std::{error::Error, fmt, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClusterDocument {
    Workspace,
    Collaboration,
}

impl fmt::Display for ClusterDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Workspace => "workspace",
            Self::Collaboration => "collaboration",
        })
    }
}

#[derive(Debug)]
pub enum ClusterFailure {
    InvalidDocumentStore,
    StateUnavailable {
        document: ClusterDocument,
        source: Option<io::Error>,
    },
    LeaseUnavailable(io::Error),
    RevisionBehind {
        durable: u64,
        mirrored: u64,
    },
    PublicationPending(io::Error),
    EventResumeFailed(io::Error),
    EventApplicationFailed {
        sequence: u64,
        source: Box<Self>,
    },
    InvalidEvent {
        sequence: u64,
        source: io::Error,
    },
    ResetIncomplete {
        target: u64,
        source: Box<Self>,
    },
    CatchUpPending {
        applied: u64,
        target: u64,
    },
    MutationOutcomeUnavailable(io::Error),
    MutationOutcomeUnknown(io::Error),
    CrdtOperation(String),
}

impl fmt::Display for ClusterFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDocumentStore => f.write_str(
                "clustered documents require a synchronous atomic store with durable publication",
            ),
            Self::StateUnavailable {
                document,
                source: Some(source),
            } => write!(f, "shared {document} load failed: {source}"),
            Self::StateUnavailable {
                document,
                source: None,
            } => write!(f, "shared {document} state is missing"),
            Self::LeaseUnavailable(source) => write!(f, "workspace lease unavailable: {source}"),
            Self::RevisionBehind { durable, mirrored } => write!(
                f,
                "durable workspace revision {durable} is behind the coordinated revision {mirrored}"
            ),
            Self::PublicationPending(source) => {
                write!(f, "cluster event publication failed: {source}")
            }
            Self::EventResumeFailed(source) => write!(f, "cluster event resume failed: {source}"),
            Self::EventApplicationFailed { sequence, source } => {
                write!(f, "could not apply cluster event {sequence}: {source}")
            }
            Self::InvalidEvent { sequence, source } => {
                write!(f, "invalid cluster event {sequence}: {source}")
            }
            Self::ResetIncomplete { target, source } => {
                write!(f, "cluster reset through {target} is incomplete: {source}")
            }
            Self::CatchUpPending { applied, target } => write!(
                f,
                "cluster event catch-up pending (applied {applied}, target {target})"
            ),
            Self::MutationOutcomeUnavailable(source) => {
                write!(f, "cluster mutation outcome unavailable: {source}")
            }
            Self::MutationOutcomeUnknown(source) => {
                write!(f, "cluster mutation outcome unconfirmed: {source}")
            }
            Self::CrdtOperation(message) => f.write_str(message),
        }
    }
}

impl Error for ClusterFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::StateUnavailable {
                source: Some(source),
                ..
            }
            | Self::LeaseUnavailable(source)
            | Self::PublicationPending(source)
            | Self::EventResumeFailed(source)
            | Self::InvalidEvent { source, .. }
            | Self::MutationOutcomeUnavailable(source)
            | Self::MutationOutcomeUnknown(source) => Some(source),
            Self::EventApplicationFailed { source, .. } | Self::ResetIncomplete { source, .. } => {
                Some(source.as_ref())
            }
            _ => None,
        }
    }
}
