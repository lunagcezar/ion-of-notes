//! Ordered delivery of transient events and durable publication records.

use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;

use super::{ClusterEvent, ClusterEventBus};
use crate::lock::LockExt;
use crate::store::ClusterDocumentStore;

#[derive(Default)]
pub(crate) struct PublicationQueue(Mutex<VecDeque<ClusterEvent>>);

impl PublicationQueue {
    pub(crate) fn len(&self) -> usize {
        self.0.lock_or_log().len()
    }

    pub(crate) fn publish(
        &self,
        bus: &dyn ClusterEventBus,
        workspace_id: &str,
        event: ClusterEvent,
    ) -> io::Result<()> {
        let mut pending = self.0.lock_or_log();
        pending.push_back(event);
        flush_transient(bus, workspace_id, &mut pending)
    }

    pub(crate) fn retry(&self, bus: &dyn ClusterEventBus, workspace_id: &str) -> io::Result<()> {
        flush_transient(bus, workspace_id, &mut self.0.lock_or_log())
    }
}

fn flush_transient(
    bus: &dyn ClusterEventBus,
    workspace_id: &str,
    pending: &mut VecDeque<ClusterEvent>,
) -> io::Result<()> {
    while let Some(event) = pending.front() {
        bus.publish(workspace_id, event.clone())?;
        pending.pop_front();
    }
    Ok(())
}

pub(crate) fn flush_durable(
    store: &dyn ClusterDocumentStore,
    bus: &dyn ClusterEventBus,
    workspace_id: &str,
) -> io::Result<()> {
    const BATCH_SIZE: usize = 256;
    let records = store.pending_cluster_publications(workspace_id, BATCH_SIZE + 1)?;
    for record in records.iter().take(BATCH_SIZE) {
        bus.publish_record(workspace_id, record)?;
        store.acknowledge_cluster_publication(workspace_id, &record.id)?;
    }
    if records.len() > BATCH_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "cluster publications remain pending",
        ));
    }
    Ok(())
}
