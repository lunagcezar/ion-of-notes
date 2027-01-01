//! Shared editing lifecycle controller for conventional and encrypted editors.
//!
//! The cycle is explicit: Clean -> Dirty -> Saving -> Clean/Dirty, with
//! Conflicted and RecoveryRequired absorbing states that suspend autosave until
//! an explicit user decision or recovery completes (spec 0830).

/// Coarse observable phase of one editing session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditingPhase {
    #[default]
    Clean,
    Dirty,
    Saving,
    ConfirmationPending,
    Conflicted,
    RecoveryRequired,
}

/// Shared recovery/edit cycle controller.
#[derive(Debug, Clone, Default)]
pub struct EditingCycle {
    phase: EditingPhase,
    has_local_draft: bool,
    conflicts: usize,
}

impl EditingCycle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn phase(&self) -> EditingPhase {
        self.phase
    }

    pub fn has_local_draft(&self) -> bool {
        self.has_local_draft
    }

    pub fn conflict_count(&self) -> usize {
        self.conflicts
    }

    pub fn autosave_allowed(&self) -> bool {
        !matches!(
            self.phase,
            EditingPhase::Conflicted | EditingPhase::RecoveryRequired
        )
    }

    /// Record whether local edits differ from the confirmed baseline while
    /// preserving absorbing conflict/recovery states.
    pub fn observe_draft(&mut self, has_draft: bool) {
        self.has_local_draft = has_draft;
        if matches!(
            self.phase,
            EditingPhase::Conflicted | EditingPhase::RecoveryRequired
        ) {
            return;
        }
        if self.phase == EditingPhase::Saving || self.phase == EditingPhase::ConfirmationPending {
            return;
        }
        self.phase = if has_draft {
            EditingPhase::Dirty
        } else {
            EditingPhase::Clean
        };
    }

    pub fn begin_save(&mut self) -> bool {
        if !self.autosave_allowed() || !self.has_local_draft {
            return false;
        }
        self.phase = EditingPhase::Saving;
        true
    }

    pub fn confirmation_pending(&mut self) {
        if self.autosave_allowed() && self.has_local_draft {
            self.phase = EditingPhase::ConfirmationPending;
        }
    }

    pub fn confirm_saved(&mut self, has_remaining_draft: bool) {
        self.has_local_draft = has_remaining_draft;
        if self.conflicts == 0 && self.phase != EditingPhase::RecoveryRequired {
            self.phase = if has_remaining_draft {
                EditingPhase::Dirty
            } else {
                EditingPhase::Clean
            };
        }
    }

    /// Record unresolved conflicts. Conflicts persist until explicit resolution
    /// even when subsequent confirmations report no new conflict list.
    pub fn record_conflicts(&mut self, conflicts: usize) {
        if conflicts > 0 {
            self.conflicts = conflicts;
            self.phase = EditingPhase::Conflicted;
        }
    }

    /// Clear conflicts only through explicit resolution. Remaining local draft
    /// content moves back to Dirty so it can be saved.
    pub fn resolve_conflicts(&mut self, has_remaining_draft: bool) {
        self.conflicts = 0;
        self.has_local_draft = has_remaining_draft;
        if self.phase != EditingPhase::RecoveryRequired {
            self.phase = if has_remaining_draft {
                EditingPhase::Dirty
            } else {
                EditingPhase::Clean
            };
        }
    }

    pub fn require_recovery(&mut self) {
        self.phase = EditingPhase::RecoveryRequired;
    }

    pub fn recovery_completed(&mut self, has_draft: bool) {
        self.has_local_draft = has_draft;
        self.conflicts = 0;
        self.phase = if has_draft {
            EditingPhase::Dirty
        } else {
            EditingPhase::Clean
        };
    }

    /// Rebind to a new session while preserving a draft flag for the caller to
    /// decide recovery; never silently treats an unsaved draft as clean.
    pub fn switch_session(&mut self, has_restored_draft: bool) {
        self.conflicts = 0;
        self.has_local_draft = has_restored_draft;
        self.phase = if has_restored_draft {
            EditingPhase::Dirty
        } else {
            EditingPhase::Clean
        };
    }
}
