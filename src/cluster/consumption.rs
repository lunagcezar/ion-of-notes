//! Bounded event consumption and acknowledgment of applied effects.

use std::io;

use super::recovery::Recovery;
use super::{ClusterEventBus, ClusterEventProgress, EventPage};

pub(crate) enum CatchUp {
    Apply(EventPage),
    Recover,
}

#[derive(Default)]
pub(crate) struct EventConsumer {
    applied: u64,
    recovery: Recovery,
}

impl EventConsumer {
    pub(crate) fn next(
        &mut self,
        bus: &dyn ClusterEventBus,
        workspace_id: &str,
    ) -> io::Result<CatchUp> {
        const BATCH_SIZE: usize = 256;
        if self.recovery.target().is_some() {
            return Ok(CatchUp::Recover);
        }
        let page = bus.resume(workspace_id, self.applied, BATCH_SIZE)?;
        if page.reset_required {
            self.recovery = Recovery::ResetPending {
                target: page.latest_seq,
            };
            Ok(CatchUp::Recover)
        } else {
            Ok(CatchUp::Apply(page))
        }
    }

    pub(crate) fn acknowledge(&mut self, sequence: u64) {
        self.applied = sequence;
    }

    pub(crate) fn progress(&self, target: u64) -> ClusterEventProgress {
        let applied = self.applied;
        if applied < target {
            ClusterEventProgress::Behind { applied, target }
        } else {
            ClusterEventProgress::Current { applied }
        }
    }

    pub(crate) fn complete_reset(&mut self) -> ClusterEventProgress {
        if let Some(target) = self.recovery.complete() {
            self.applied = target;
            ClusterEventProgress::Resynced { applied: target }
        } else {
            self.progress(self.applied)
        }
    }
}
