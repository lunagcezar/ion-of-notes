//! Shared ownership-window validity helpers for PostgreSQL leases.
//!
//! Workspace leases and worker leases keep different identities and renewal
//! contracts, but both must report usable ownership only while the
//! authoritative database clock is inside the returned expiry window.

/// A lease validity window expressed in PostgreSQL milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LeaseWindow {
    pub(super) expires_at_ms: u64,
}

impl LeaseWindow {
    pub(super) fn from_expiry(expires_at_ms: u64) -> Self {
        Self { expires_at_ms }
    }

    /// Whether ownership is usable at `now_ms` (strictly before expiry).
    pub(super) fn is_active_at(&self, now_ms: u64) -> bool {
        self.expires_at_ms > now_ms
    }

    /// Remaining lifetime in milliseconds, clamped to zero.
    pub(super) fn remaining_ms(&self, now_ms: u64) -> u64 {
        self.expires_at_ms.saturating_sub(now_ms)
    }
}

/// Validate that a returned ownership expiration is still in the future at
/// the authoritative post-commit timestamp.
pub(super) fn validate_returned_ownership(expires_at_ms: u64, now_ms: u64) -> bool {
    LeaseWindow::from_expiry(expires_at_ms).remaining_ms(now_ms) > 0
}
