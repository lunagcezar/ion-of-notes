//! Pending recovery from a gap in retained cluster history.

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
