//! Pending recovery from a gap in retained cluster history.

use std::time::Duration;

/// Classified outcome for one remote collaborative reseed attempt (spec 466).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReseedOutcome {
    /// The authoritative replacement update applied to the local document.
    Applied,
    /// Neither the event nor the local cache had an initialized document.
    NoLocalDocument,
    /// No authoritative replacement/update was available for an expected document.
    MissingAuthoritativeUpdate,
    /// The carried replacement bytes or Yrs update could not be decoded.
    InvalidUpdate,
    /// The update could not apply to the local document generation.
    IncompatibleGeneration,
    /// Local recovery failed and the document requires an authoritative reload.
    RequiresReload,
}

/// Cumulative distributed CRDT recovery observations (spec 466).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecoveryMetrics {
    pub authoritative_reseed_applications: u64,
    pub missing_reseed_updates: u64,
    pub local_generation_reconstructions: u64,
    pub incompatible_generations: u64,
    pub documents_requiring_reload: u64,
    pub recovery_failures: u64,
    pub recovery_completions: u64,
    pub recovery_completion_micros_total: u64,
    pub max_recovery_micros: u64,
    pub outstanding_recoveries: u64,
}

impl RecoveryMetrics {
    pub fn record(&mut self, outcome: ReseedOutcome) {
        match outcome {
            ReseedOutcome::Applied => {
                self.authoritative_reseed_applications =
                    self.authoritative_reseed_applications.saturating_add(1);
            }
            ReseedOutcome::NoLocalDocument => {}
            ReseedOutcome::MissingAuthoritativeUpdate => {
                self.missing_reseed_updates = self.missing_reseed_updates.saturating_add(1);
            }
            ReseedOutcome::InvalidUpdate => {
                self.incompatible_generations = self.incompatible_generations.saturating_add(1);
            }
            ReseedOutcome::IncompatibleGeneration => {
                self.incompatible_generations = self.incompatible_generations.saturating_add(1);
            }
            ReseedOutcome::RequiresReload => {
                self.documents_requiring_reload = self.documents_requiring_reload.saturating_add(1);
            }
        }
    }

    pub fn begin_recovery(&mut self) {
        self.outstanding_recoveries = self.outstanding_recoveries.saturating_add(1);
    }

    pub fn complete_recovery(&mut self, elapsed: Duration) {
        self.outstanding_recoveries = self.outstanding_recoveries.saturating_sub(1);
        self.recovery_completions = self.recovery_completions.saturating_add(1);
        let micros = elapsed.as_micros().min(u64::MAX as u128) as u64;
        self.recovery_completion_micros_total =
            self.recovery_completion_micros_total.saturating_add(micros);
        self.max_recovery_micros = self.max_recovery_micros.max(micros);
    }

    pub fn record_recovery_failure(&mut self) {
        self.recovery_failures = self.recovery_failures.saturating_add(1);
    }
}

#[derive(Default)]
pub(super) enum Recovery {
    #[default]
    Current,
    ResetPending {
        target: u64,
    },
}

impl Recovery {
    pub(super) fn target(&self) -> Option<u64> {
        match *self {
            Self::Current => None,
            Self::ResetPending { target } => Some(target),
        }
    }

    pub(super) fn complete(&mut self) -> Option<u64> {
        std::mem::take(self).target()
    }
}
