//! Integrates cluster coordinators with workspace, collaboration and realtime state.

use super::WorkspaceServer;
use crate::cluster::consumption::{CatchUp, EventConsumer};
use crate::cluster::publication::{self, PublicationQueue};
use crate::cluster::{
    ClusterDocument, ClusterEvent, ClusterEventProgress, ClusterFailure, ClusterMutationIdentity,
    ClusterWiring, WorkspaceLease,
};
use crate::lock::LockExt;
use std::io;
use std::sync::Arc;
use std::time::Duration;
use yrs::{Update, updates::decoder::Decode};

const CLUSTER_LEASE_TIMEOUT: Duration = Duration::from_secs(5);

struct AppliedRemoteReseeds {
    applied: std::collections::HashSet<String>,
    resets: Vec<(String, Vec<u8>, u64)>,
}

impl WorkspaceServer {
    /// Attach multi-node coordination adapters (ADR-023, specs 402-406).
    pub fn attach_cluster(&mut self, cluster: crate::cluster::ClusterWiring) {
        self.content_store = Some(cluster.content().clone());
        self.cluster = Some(cluster);
        self.cluster_consumer = EventConsumer::default();
        self.cluster_pending = PublicationQueue::default();
        self.runtime
            .cluster_recovery_required
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.forget_cluster_projection();
    }

    /// Cache authoritative revisions only when they belong to the local
    /// coherent snapshot loaded or committed in the same operation. Revisions
    /// are never fetched in a separate transaction to validate an older
    /// snapshot (spec 524).
    pub(super) fn remember_cluster_projection(&self, revisions: crate::store::ClusterRevisions) {
        if revisions.workspace == self.workspace.version
            && revisions.collaboration == self.collab.version
        {
            *self.runtime.cluster_projection.lock_or_log() = Some(revisions);
        } else {
            self.forget_cluster_projection();
        }
    }

    pub(super) fn forget_cluster_projection(&self) {
        *self.runtime.cluster_projection.lock_or_log() = None;
        *self.runtime.cluster_page_markers.lock_or_log() = None;
    }

    pub(super) fn remember_cluster_page_markers(
        &self,
        markers: Vec<crate::store::ClusterPageMarker>,
    ) {
        *self.runtime.cluster_page_markers.lock_or_log() = Some(
            markers
                .into_iter()
                .map(|entry| (entry.page_id, entry.marker))
                .collect(),
        );
    }

    fn forget_cluster_page_markers(&self) {
        *self.runtime.cluster_page_markers.lock_or_log() = None;
    }

    /// Drop cached page markers affected by a local clustered write so the
    /// next delta load treats those pages as changed (spec 559).
    pub(super) fn invalidate_cluster_page_markers(
        &self,
        scope: &crate::cluster::ClusterWriteScope,
    ) {
        use crate::cluster::ClusterWriteScope;
        let mut guard = self.runtime.cluster_page_markers.lock_or_log();
        if matches!(scope, ClusterWriteScope::Full) {
            *guard = None;
            return;
        }
        let Some(markers) = guard.as_mut() else {
            return;
        };
        match scope {
            ClusterWriteScope::MetadataOnly | ClusterWriteScope::Full => {}
            ClusterWriteScope::Page(page_id) | ClusterWriteScope::Block { page_id, .. } => {
                markers.remove(page_id);
            }
            ClusterWriteScope::Pages { changed, removed } => {
                for page_id in changed {
                    markers.remove(page_id);
                }
                for page_id in removed {
                    markers.remove(page_id);
                }
            }
        }
    }

    fn apply_cluster_projection_delta(
        &mut self,
        delta: crate::store::ClusterProjectionDelta,
    ) -> Result<bool, ClusterFailure> {
        if delta.workspace_head.version != delta.revisions.workspace {
            return Ok(false);
        }
        let collaboration = match delta.collaboration {
            Some(collaboration) => collaboration,
            None if self.collab.version == delta.revisions.collaboration => self.collab.clone(),
            None => return Ok(false),
        };
        if collaboration.version != delta.revisions.collaboration {
            return Ok(false);
        }
        let mut pages: std::collections::BTreeMap<String, crate::model::Page> = self
            .workspace
            .pages
            .iter()
            .cloned()
            .map(|page| (page.id.clone(), page))
            .collect();
        for removed in &delta.removed_pages {
            pages.remove(removed);
        }
        for changed in &delta.changed_pages {
            pages.insert(changed.page.id.clone(), changed.page.clone());
        }
        let mut ordered = Vec::with_capacity(delta.page_order.len());
        for page_id in &delta.page_order {
            let Some(page) = pages.remove(page_id) else {
                return Ok(false);
            };
            ordered.push(page);
        }
        if !pages.is_empty() {
            return Ok(false);
        }
        let head = delta.workspace_head;
        let mut workspace = crate::model::Workspace::from_stored_parts(
            head.name,
            ordered,
            head.version,
            head.settings,
            head.databases,
            head.data_sources,
            head.views,
            head.comments,
            head.file_uploads,
            head.assets,
        );
        workspace.revision_digest = head.revision_digest;
        self.workspace = workspace;
        self.collab = collaboration;
        self.remember_persisted_workspace();
        let mut markers = self
            .runtime
            .cluster_page_markers
            .lock_or_log()
            .clone()
            .unwrap_or_default();
        for removed in &delta.removed_pages {
            markers.remove(removed);
        }
        for changed in &delta.changed_pages {
            markers.insert(changed.page.id.clone(), changed.marker.clone());
        }
        *self.runtime.cluster_page_markers.lock_or_log() = Some(markers);
        self.remember_cluster_projection(delta.revisions);
        self.finish_cluster_recovery();
        self.publish_snapshot();
        Ok(true)
    }

    /// Invalidate the cached projection and require an authoritative reload
    /// before the next clustered request may reuse or serve local state.
    pub(super) fn require_cluster_recovery(&self) {
        self.forget_cluster_projection();
        self.runtime
            .cluster_recovery_required
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(super) fn finish_cluster_recovery(&self) {
        self.runtime
            .cluster_recovery_required
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    fn cluster_projection_is_current(&self) -> Result<bool, ClusterFailure> {
        if self
            .runtime
            .cluster_recovery_required
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(false);
        }
        let Some(store) = &self.persistence.cluster_documents else {
            return Ok(false);
        };
        let Some(revisions) =
            store
                .cluster_revisions()
                .map_err(|source| ClusterFailure::StateUnavailable {
                    document: ClusterDocument::Workspace,
                    source: Some(source),
                })?
        else {
            return Ok(false);
        };
        let cached = self.runtime.cluster_projection.lock_or_log().clone();
        Ok(cached.as_ref() == Some(&revisions)
            && self.workspace.version == revisions.workspace
            && self.collab.version == revisions.collaboration)
    }

    /// Reuse the local projection when authoritative revisions match the last
    /// coherent load/write; otherwise apply a page delta when the adapter can
    /// compare page markers, falling back to one complete committed snapshot.
    pub(super) fn ensure_cluster_projection_current(&mut self) -> Result<(), ClusterFailure> {
        if self.cluster_projection_is_current()? {
            return Ok(());
        }
        if let Some(store) = &self.persistence.cluster_documents {
            let previous = self.runtime.cluster_projection.lock_or_log().clone();
            let markers: Option<Vec<crate::store::ClusterPageMarker>> = self
                .runtime
                .cluster_page_markers
                .lock_or_log()
                .as_ref()
                .map(|markers| {
                    markers
                        .iter()
                        .map(|(page_id, marker)| crate::store::ClusterPageMarker {
                            page_id: page_id.clone(),
                            marker: marker.clone(),
                        })
                        .collect()
                });
            if let (Some(previous), Some(markers)) = (previous, markers) {
                match store.load_cluster_projection_delta(&previous, &markers) {
                    Ok(Some(delta)) => {
                        if self.apply_cluster_projection_delta(delta)? {
                            return Ok(());
                        }
                    }
                    Ok(None) => {}
                    Err(source) => {
                        return Err(ClusterFailure::StateUnavailable {
                            document: ClusterDocument::Workspace,
                            source: Some(source),
                        });
                    }
                }
            }
        }
        self.sync_cluster_state()
    }

    /// Number of cluster events queued after a failed publication attempt.
    pub fn pending_cluster_events(&self) -> usize {
        self.cluster_pending.len()
    }

    pub fn cluster(&self) -> Option<&crate::cluster::ClusterWiring> {
        self.cluster.as_ref()
    }

    /// Clone the lightweight cluster wiring handles so worker lease
    /// coordination can run after the shared server lock is released (spec
    /// 555). The wiring contains only shared Arc adapter handles and node id.
    pub fn cluster_wiring(&self) -> Option<crate::cluster::ClusterWiring> {
        self.cluster.clone()
    }

    /// Attach a bounded background cluster-maintenance adapter (spec 557).
    pub fn attach_cluster_maintenance(
        &mut self,
        maintenance: Arc<dyn crate::cluster::ClusterMaintenance>,
    ) {
        self.attach_cluster_maintenance_with_interval(
            maintenance,
            super::default_cluster_maintenance_interval(),
        );
    }

    /// Attach maintenance with an explicit interval (used by embeddings and
    /// deterministic scheduler tests).
    pub fn attach_cluster_maintenance_with_interval(
        &mut self,
        maintenance: Arc<dyn crate::cluster::ClusterMaintenance>,
        interval: Duration,
    ) {
        self.cluster_maintenance = Some(maintenance);
        self.cluster_maintenance_interval = interval.max(Duration::from_millis(10));
    }

    pub fn cluster_maintenance(&self) -> Option<Arc<dyn crate::cluster::ClusterMaintenance>> {
        self.cluster_maintenance.clone()
    }

    pub fn cluster_maintenance_interval(&self) -> Duration {
        self.cluster_maintenance_interval
    }

    /// Run one bounded maintenance slice directly (startup/manual/test entry
    /// point); background serving uses the same adapter method.
    pub fn run_cluster_maintenance(
        &self,
        after_workspace: Option<&str>,
    ) -> io::Result<Option<crate::cluster::ClusterMaintenanceReport>> {
        let Some(maintenance) = &self.cluster_maintenance else {
            return Ok(None);
        };
        maintenance
            .run_cluster_maintenance(after_workspace)
            .map(Some)
    }

    pub fn has_cluster(&self) -> bool {
        self.cluster.is_some()
    }

    /// Cumulative distributed recovery outcomes and latency observations (spec 466).
    pub fn cluster_recovery_metrics(&self) -> crate::cluster::RecoveryMetrics {
        self.cluster_recovery
    }

    /// Replace the upload content backend with a shared content store.
    pub fn use_content_store(&mut self, store: Arc<dyn crate::cluster::ContentStore>) {
        self.content_store = Some(store);
    }

    pub(super) fn acquire_cluster_lease(
        &self,
        cluster: &ClusterWiring,
    ) -> Result<WorkspaceLease, ClusterFailure> {
        cluster
            .revision()
            .acquire(
                &self.workspace.settings.id,
                cluster.node_id(),
                CLUSTER_LEASE_TIMEOUT,
            )
            .map_err(ClusterFailure::LeaseUnavailable)
    }

    /// Run a background mutation under the shared workspace lease after
    /// synchronizing authoritative state and catching up cluster events.
    pub(super) fn with_cluster_guard<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        let Some(cluster) = self.cluster.clone() else {
            return operation(self);
        };
        let lease = self
            .acquire_cluster_lease(&cluster)
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.prepare_cluster_projection(&cluster, &lease)
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.begin_cluster_write(&cluster, &lease);
        let before = self.workspace.version;
        let result = operation(self);
        if result.is_ok() && self.workspace.version > before {
            self.mirror_cluster_revision(&cluster, &lease);
        }
        self.end_cluster_write();
        drop(lease);
        result
    }

    /// Reload the latest shared durable workspace and collaboration state.
    ///
    /// A clustered request fails closed when the authoritative state cannot be
    /// loaded or is missing; it never serves stale authorization or content.
    pub fn sync_cluster_state(&mut self) -> Result<(), ClusterFailure> {
        if self.cluster.is_none() {
            return Ok(());
        }
        if self.persistence.cluster_documents.is_none() || self.persistence.async_writer.is_some() {
            return Err(ClusterFailure::InvalidDocumentStore);
        }
        self.forget_cluster_projection();
        let loaded = if let Some(store) = self.persistence.cluster_documents.clone() {
            match store.load_cluster_projection().map_err(|source| {
                ClusterFailure::StateUnavailable {
                    document: ClusterDocument::Workspace,
                    source: Some(source),
                }
            })? {
                Some(projection) => Some((
                    projection.snapshot,
                    Some(projection.revisions),
                    Some(projection.page_markers),
                )),
                None => store
                    .load_cluster_snapshot()
                    .map_err(|source| ClusterFailure::StateUnavailable {
                        document: ClusterDocument::Workspace,
                        source: Some(source),
                    })?
                    .map(|snapshot| (snapshot, None, None)),
            }
        } else {
            None
        };
        if let Some((snapshot, revisions, page_markers)) = loaded {
            self.workspace = snapshot.workspace;
            self.collab = snapshot.collaboration;
            self.remember_persisted_workspace();
            if let Some(revisions) = revisions {
                self.remember_cluster_projection(revisions);
            }
            if let Some(page_markers) = page_markers {
                self.remember_cluster_page_markers(page_markers);
            } else {
                self.forget_cluster_page_markers();
            }
            self.finish_cluster_recovery();
            self.publish_snapshot();
            return Ok(());
        }
        let workspace = require_document(
            self.persistence.workspace_store.load(),
            ClusterDocument::Workspace,
        )?;
        let collab = require_document(
            self.persistence.collab_store.load(),
            ClusterDocument::Collaboration,
        )?;
        self.workspace = workspace;
        self.collab = collab;
        self.remember_persisted_workspace();
        self.finish_cluster_recovery();
        self.publish_snapshot();
        Ok(())
    }

    pub(super) fn prepare_cluster_projection(
        &mut self,
        cluster: &ClusterWiring,
        lease: &WorkspaceLease,
    ) -> Result<(), ClusterFailure> {
        self.ensure_cluster_projection_current()?;
        let durable = self.workspace.version;
        let mirrored = lease.revision();
        if durable < mirrored {
            return Err(ClusterFailure::RevisionBehind { durable, mirrored });
        }
        if durable > mirrored {
            self.mirror_cluster_revision(cluster, lease);
        }
        self.require_current_cluster_events()
    }

    pub(super) fn mirror_cluster_revision(&self, cluster: &ClusterWiring, lease: &WorkspaceLease) {
        let revision = self.workspace.version;
        if let Err(error) = cluster.revision().commit_lease(lease, revision) {
            tracing::warn!(%error, workspace = lease.workspace_id(), revision,
                "durable workspace revision has not reached the cluster mirror");
        }
    }

    /// Apply one bounded page of cross-node events since the local cursor.
    pub fn cluster_pull_events(&mut self) -> Result<ClusterEventProgress, ClusterFailure> {
        let Some(cluster) = self.cluster.clone() else {
            return Ok(self.cluster_consumer.progress(0));
        };
        let bus = cluster.events().as_ref();
        self.cluster_pending
            .retry(bus, &self.workspace.settings.id)
            .map_err(ClusterFailure::PublicationPending)?;
        self.flush_cluster_publications()
            .map_err(ClusterFailure::PublicationPending)?;
        let batch = self
            .cluster_consumer
            .next(bus, &self.workspace.settings.id)
            .map_err(ClusterFailure::EventResumeFailed)?;
        match batch {
            CatchUp::Apply(page) => {
                for envelope in page.events {
                    let applied =
                        self.apply_cluster_event(cluster.node_id(), envelope.seq, envelope.event);
                    match applied {
                        Ok(()) => {}
                        Err(error @ ClusterFailure::InvalidEvent { .. }) => {
                            self.cluster_consumer.require_reset(envelope.seq);
                            return Err(error);
                        }
                        Err(source) => {
                            return Err(ClusterFailure::EventApplicationFailed {
                                sequence: envelope.seq,
                                source: Box::new(source),
                            });
                        }
                    }
                    self.cluster_consumer.acknowledge(envelope.seq);
                }
                Ok(self.cluster_consumer.progress(page.latest_seq))
            }
            CatchUp::Recover { target } => {
                self.recover_cluster_reset()
                    .map_err(|source| ClusterFailure::ResetIncomplete {
                        target,
                        source: Box::new(source),
                    })
            }
        }
    }

    fn apply_cluster_event(
        &mut self,
        local_node: &str,
        sequence: u64,
        event: ClusterEvent,
    ) -> Result<(), ClusterFailure> {
        match event {
            ClusterEvent::ChangeWithReseed {
                node_id,
                change,
                reseeds,
            } if node_id != local_node => {
                let remote = self.apply_remote_reseeds(sequence, &reseeds);
                let mut applied = remote.applied;
                self.ensure_cluster_projection_current()?;
                match self.refresh_cluster_crdt_documents() {
                    Ok(stored) => {
                        for page_id in &stored {
                            if !applied.contains(page_id) {
                                self.cluster_recovery
                                    .record(crate::cluster::ReseedOutcome::Applied);
                            }
                        }
                        applied.extend(stored);
                    }
                    Err(error) => {
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::RequiresReload);
                        self.cluster_recovery.record_recovery_failure();
                        return Err(ClusterFailure::CrdtOperation(error));
                    }
                }
                if matches!(change.op, crate::collab::ChangeOp::Replace) {
                    self.crdt.reset_missing(&self.workspace);
                    let pending: Vec<String> = self
                        .crdt
                        .page_ids()
                        .into_iter()
                        .filter(|page_id| !applied.contains(page_id))
                        .collect();
                    for page_id in pending {
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::MissingAuthoritativeUpdate);
                        if let Err(error) = self.crdt.reseed_page(&self.workspace, &page_id) {
                            tracing::warn!(%error, %page_id, "remote workspace replacement local CRDT reseed failed; dropping document");
                            self.crdt.reset_page(&page_id);
                            self.cluster_recovery
                                .record(crate::cluster::ReseedOutcome::RequiresReload);
                            self.cluster_recovery.record_recovery_failure();
                        } else {
                            self.cluster_recovery.local_generation_reconstructions = self
                                .cluster_recovery
                                .local_generation_reconstructions
                                .saturating_add(1);
                        }
                    }
                } else if self.workspace.page(&change.page_id).is_none() {
                    self.crdt.reset_page(&change.page_id);
                } else if !applied.contains(&change.page_id)
                    && self.crdt.contains_page(&change.page_id)
                {
                    self.cluster_recovery
                        .record(crate::cluster::ReseedOutcome::MissingAuthoritativeUpdate);
                    if let Err(error) = self.crdt.reseed_page(&self.workspace, &change.page_id) {
                        tracing::warn!(%error, page_id = %change.page_id, "remote page change local CRDT reseed failed; dropping document");
                        self.crdt.reset_page(&change.page_id);
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::RequiresReload);
                        self.cluster_recovery.record_recovery_failure();
                    } else {
                        self.cluster_recovery.local_generation_reconstructions = self
                            .cluster_recovery
                            .local_generation_reconstructions
                            .saturating_add(1);
                    }
                }
                self.realtime.publish_change(change);
                for (page_id, update, generation) in remote.resets {
                    self.realtime
                        .publish_crdt_reset(&page_id, &update, generation);
                }
            }
            ClusterEvent::Change { node_id, change } if node_id != local_node => {
                self.ensure_cluster_projection_current()?;
                match self.refresh_cluster_crdt_documents() {
                    Ok(stored) if stored.contains(&change.page_id) => {}
                    Ok(_) => {
                        if self.crdt.contains_page(&change.page_id) {
                            self.cluster_recovery
                                .record(crate::cluster::ReseedOutcome::MissingAuthoritativeUpdate);
                        }
                        if let Err(error) = self.crdt.reseed_page(&self.workspace, &change.page_id)
                        {
                            tracing::warn!(%error, page_id = %change.page_id, "cluster CRDT reseed failed; dropping document");
                            self.crdt.reset_page(&change.page_id);
                            self.cluster_recovery
                                .record(crate::cluster::ReseedOutcome::RequiresReload);
                            self.cluster_recovery.record_recovery_failure();
                        } else {
                            self.cluster_recovery.local_generation_reconstructions = self
                                .cluster_recovery
                                .local_generation_reconstructions
                                .saturating_add(1);
                        }
                    }
                    Err(error) => {
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::RequiresReload);
                        self.cluster_recovery.record_recovery_failure();
                        return Err(ClusterFailure::CrdtOperation(error));
                    }
                }
                self.realtime.publish_change(change);
            }
            ClusterEvent::Awareness { node_id, awareness } if node_id != local_node => {
                self.realtime.update_awareness(awareness);
            }
            ClusterEvent::CrdtUpdate {
                node_id,
                page_id,
                update,
            } if node_id != local_node => {
                use base64::Engine as _;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(update)
                    .map_err(|error| ClusterFailure::InvalidEvent {
                        sequence,
                        source: io::Error::new(io::ErrorKind::InvalidData, error),
                    })?;
                let before_generation = self.crdt.generation(&page_id);
                let update =
                    Update::decode_v1(&bytes).map_err(|error| ClusterFailure::InvalidEvent {
                        sequence,
                        source: io::Error::new(io::ErrorKind::InvalidData, error),
                    })?;
                self.apply_remote_crdt_update(&page_id, update)
                    .map_err(ClusterFailure::CrdtOperation)?;
                let after_generation = self.crdt.generation(&page_id);
                if after_generation != before_generation {
                    if let Some(state) = self.crdt.encoded_document_state(&page_id) {
                        self.realtime.publish_crdt_reset(
                            &page_id,
                            &state,
                            after_generation.unwrap_or(0),
                        );
                    }
                } else {
                    self.realtime.publish_crdt_update(&page_id, &bytes);
                }
            }
            ClusterEvent::PresenceLeft {
                node_id,
                session_id,
            } if node_id != local_node => {
                self.realtime.leave(&session_id);
            }
            ClusterEvent::AccessChanged { node_id, .. } if node_id != local_node => {
                self.ensure_cluster_projection_current()?;
                self.clear_session_caches();
            }
            ClusterEvent::AuthChanged { node_id, .. } if node_id != local_node => {
                self.clear_session_caches();
            }
            _ => {}
        }
        Ok(())
    }

    fn recover_cluster_reset(&mut self) -> Result<ClusterEventProgress, ClusterFailure> {
        self.sync_cluster_state()?;
        let started = std::time::Instant::now();
        self.cluster_recovery.begin_recovery();
        if let Err(error) = self.refresh_cluster_crdt_documents() {
            tracing::warn!(%error, "cluster reset authoritative CRDT reload failed; reseeding locally");
            self.cluster_recovery.record_recovery_failure();
            let pages = self.crdt.page_ids().len() as u64;
            match self.crdt.reseed_all(&self.workspace) {
                Ok(()) => {
                    self.cluster_recovery.local_generation_reconstructions = self
                        .cluster_recovery
                        .local_generation_reconstructions
                        .saturating_add(pages);
                }
                Err(error) => {
                    tracing::warn!(%error, "cluster reset CRDT reseed failed; dropping documents");
                    self.crdt.reset_all();
                    self.cluster_recovery.documents_requiring_reload = self
                        .cluster_recovery
                        .documents_requiring_reload
                        .saturating_add(pages);
                }
            }
        }
        self.cluster_recovery.complete_recovery(started.elapsed());
        self.clear_session_caches();
        self.realtime
            .publish_resync("cluster event stream was reset; reload the workspace snapshot");
        Ok(self.cluster_consumer.complete_reset())
    }

    pub(super) fn require_current_cluster_events(&mut self) -> Result<(), ClusterFailure> {
        match self.cluster_pull_events()? {
            ClusterEventProgress::Behind { applied, target }
            | ClusterEventProgress::Ahead { applied, target } => {
                Err(ClusterFailure::CatchUpPending { applied, target })
            }
            ClusterEventProgress::Current { .. } | ClusterEventProgress::Resynced { .. } => Ok(()),
        }
    }

    fn apply_remote_reseeds(
        &mut self,
        _sequence: u64,
        reseeds: &[crate::cluster::CrdtReseed],
    ) -> AppliedRemoteReseeds {
        use base64::Engine as _;
        let mut applied = std::collections::HashSet::new();
        let mut resets = Vec::new();
        for reseed in reseeds {
            if !self.crdt.contains_page(&reseed.page_id) {
                self.cluster_recovery
                    .record(crate::cluster::ReseedOutcome::NoLocalDocument);
                continue;
            }
            let bytes = match base64::engine::general_purpose::STANDARD.decode(&reseed.update) {
                Ok(bytes) => bytes,
                Err(error) => {
                    tracing::warn!(%error, page_id = %reseed.page_id, "cluster CRDT reseed update decode failed; will reseed locally");
                    self.cluster_recovery
                        .record(crate::cluster::ReseedOutcome::InvalidUpdate);
                    continue;
                }
            };
            if reseed.reset {
                match self.crdt.install_document_state(&reseed.page_id, &bytes) {
                    Ok(()) => {
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::Applied);
                        applied.insert(reseed.page_id.clone());
                        resets.push((reseed.page_id.clone(), bytes, reseed.generation));
                    }
                    Err(error) => {
                        tracing::warn!(%error, page_id = %reseed.page_id, "cluster CRDT checkpoint state failed; will reseed locally");
                        self.cluster_recovery
                            .record(crate::cluster::ReseedOutcome::IncompatibleGeneration);
                    }
                }
                continue;
            }
            let update = match Update::decode_v1(&bytes) {
                Ok(update) => update,
                Err(error) => {
                    tracing::warn!(%error, page_id = %reseed.page_id, "cluster CRDT reseed update parse failed; will reseed locally");
                    self.cluster_recovery
                        .record(crate::cluster::ReseedOutcome::InvalidUpdate);
                    continue;
                }
            };
            match self.crdt.apply_decoded_update(&reseed.page_id, update) {
                Ok(()) => {
                    self.cluster_recovery
                        .record(crate::cluster::ReseedOutcome::Applied);
                    applied.insert(reseed.page_id.clone());
                }
                Err(error) => {
                    tracing::warn!(%error, page_id = %reseed.page_id, "cluster CRDT reseed update failed; will reseed locally");
                    self.cluster_recovery
                        .record(crate::cluster::ReseedOutcome::IncompatibleGeneration);
                }
            }
        }
        AppliedRemoteReseeds { applied, resets }
    }

    /// Apply a remote node's CRDT update under the authoritative persisted
    /// document when available, otherwise fall back to the local document.
    fn apply_remote_crdt_update(&mut self, page_id: &str, update: Update) -> Result<(), String> {
        if let Some(store) = self.persistence.cluster_documents.clone() {
            let workspace_id = self.workspace.settings.id.clone();
            if let Some(bytes) = store
                .load_cluster_crdt_document(&workspace_id, page_id)
                .map_err(|error| format!("shared CRDT document load failed: {error}"))?
            {
                self.crdt.install_document_state(page_id, &bytes)?;
                if self.workspace.page(page_id).is_some() {
                    self.crdt.project(&mut self.workspace, page_id)?;
                    self.publish_snapshot_throttled();
                }
                return Ok(());
            }
        }
        if !self.crdt.contains_page(page_id) {
            return Ok(());
        }
        self.crdt.apply_decoded_update(page_id, update)?;
        if self.workspace.page(page_id).is_some() {
            self.crdt.project(&mut self.workspace, page_id)?;
            self.publish_snapshot_throttled();
        }
        Ok(())
    }

    /// Load an authoritative collaborative document into the local cache when
    /// it exists in shared storage without creating a missing document.
    pub(super) fn hydrate_cluster_crdt_page(&mut self, page_id: &str) -> Result<(), String> {
        if self.cluster.is_none() {
            return Ok(());
        }
        let Some(store) = self.persistence.cluster_documents.clone() else {
            return Ok(());
        };
        let workspace_id = self.workspace.settings.id.clone();
        if let Some(bytes) = store
            .load_cluster_crdt_document(&workspace_id, page_id)
            .map_err(|error| format!("shared CRDT document load failed: {error}"))?
            && self.crdt.encoded_document_state(page_id).as_deref() != Some(bytes.as_slice())
        {
            self.crdt.install_document_state(page_id, &bytes)?;
        }
        Ok(())
    }

    /// Load every authoritative collaborative document for a whole-workspace
    /// replacement without creating documents that were never initialized.
    pub(super) fn hydrate_cluster_crdt_documents(&mut self) -> Result<(), String> {
        if self.cluster.is_none() {
            return Ok(());
        }
        let Some(store) = self.persistence.cluster_documents.clone() else {
            return Ok(());
        };
        let workspace_id = self.workspace.settings.id.clone();
        let documents = store
            .cluster_crdt_documents(&workspace_id)
            .map_err(|error| format!("shared CRDT documents load failed: {error}"))?;
        for (page_id, bytes) in documents {
            if self.crdt.encoded_document_state(&page_id).as_deref() != Some(bytes.as_slice()) {
                self.crdt.install_document_state(&page_id, &bytes)?;
            }
        }
        Ok(())
    }

    /// Ensure a clustered CRDT operation uses the single authoritative
    /// document generation. Missing documents seed lazily and are persisted
    /// under the caller's workspace lease.
    pub(super) fn ensure_cluster_crdt_page(&mut self, page_id: &str) -> Result<(), String> {
        if self.cluster.is_none() {
            return Ok(());
        }
        if self.workspace.page(page_id).is_none() {
            return Err(format!("page not found: {page_id}"));
        }
        let Some(store) = self.persistence.cluster_documents.clone() else {
            return Ok(());
        };
        let workspace_id = self.workspace.settings.id.clone();
        let local = self.crdt.encoded_document_state(page_id);
        let stored = store
            .load_cluster_crdt_document(&workspace_id, page_id)
            .map_err(|error| format!("shared CRDT document load failed: {error}"))?;
        match (local, stored) {
            (Some(local), Some(stored)) => {
                if local != stored {
                    self.crdt.install_document_state(page_id, &stored)?;
                }
            }
            (None, Some(stored)) => {
                self.crdt.install_document_state(page_id, &stored)?;
            }
            (Some(local), None) => {
                self.persist_cluster_crdt_document_fenced(&workspace_id, page_id, &local)
                    .map_err(|error| format!("shared CRDT document save failed: {error}"))?;
            }
            (None, None) => {
                self.crdt.ensure_page(&self.workspace, page_id)?;
                let state = self
                    .crdt
                    .encoded_document_state(page_id)
                    .ok_or_else(|| format!("page not found: {page_id}"))?;
                self.persist_cluster_crdt_document_fenced(&workspace_id, page_id, &state)
                    .map_err(|error| format!("shared CRDT document save failed: {error}"))?;
            }
        }
        Ok(())
    }

    /// Replace the local collaborative cache with persisted authoritative
    /// states and return the stored page ids.
    fn refresh_cluster_crdt_documents(
        &mut self,
    ) -> Result<std::collections::HashSet<String>, String> {
        if self.cluster.is_none() {
            return Ok(std::collections::HashSet::new());
        }
        let Some(store) = self.persistence.cluster_documents.clone() else {
            return Ok(std::collections::HashSet::new());
        };
        let workspace_id = self.workspace.settings.id.clone();
        let mut documents = store
            .cluster_crdt_documents(&workspace_id)
            .map_err(|error| format!("shared CRDT documents load failed: {error}"))?;
        documents.retain(|(page_id, _)| self.workspace.page(page_id).is_some());
        let pages = documents
            .iter()
            .map(|(page_id, _)| page_id.clone())
            .collect();
        self.crdt.replace_documents(&documents)?;
        Ok(pages)
    }

    pub(crate) fn cluster_publish(&self, event: ClusterEvent) {
        let Some(cluster) = &self.cluster else {
            return;
        };
        if let Err(error) = self.cluster_pending.publish(
            cluster.events().as_ref(),
            &self.workspace.settings.id,
            event,
        ) {
            tracing::warn!(%error, "cluster event publication failed; queued for retry");
        }
    }

    pub(super) fn flush_cluster_publications(&self) -> io::Result<()> {
        let Some(cluster) = &self.cluster else {
            return Ok(());
        };
        let store = self.persistence.cluster_documents.as_ref().ok_or_else(|| {
            io::Error::other("cluster document store with durable publication is unavailable")
        })?;
        publication::flush_durable(
            store.as_ref(),
            cluster.events().as_ref(),
            &self.workspace.settings.id,
        )
    }

    /// Broadcast a departed realtime session so other nodes expire it.
    pub(crate) fn publish_presence_left(&self, session_id: &str) {
        let Some(cluster) = &self.cluster else {
            return;
        };
        self.cluster_publish(crate::cluster::ClusterEvent::PresenceLeft {
            node_id: cluster.node_id().to_string(),
            session_id: session_id.to_string(),
        });
    }

    pub fn cluster_subscribe(
        &self,
        workspace_id: &str,
    ) -> Option<tokio::sync::broadcast::Receiver<crate::cluster::ClusterSubscriptionEvent>> {
        self.cluster.as_ref()?.events().subscribe(workspace_id).ok()
    }

    pub fn claim_worker_job(
        &self,
        job_id: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> std::io::Result<Option<crate::cluster::JobLease>> {
        let Some(cluster) = self.cluster.clone() else {
            return Ok(None);
        };
        cluster.claim_worker(job_id, now_ms, ttl_ms)
    }

    pub fn renew_worker_job(
        &self,
        lease: &crate::cluster::JobLease,
        now_ms: u64,
        ttl_ms: u64,
    ) -> std::io::Result<Option<crate::cluster::JobLease>> {
        let Some(cluster) = self.cluster.clone() else {
            return Ok(None);
        };
        cluster.renew_worker(lease, now_ms, ttl_ms)
    }

    pub fn release_worker_job(&self, lease: &crate::cluster::JobLease) -> std::io::Result<()> {
        let Some(cluster) = self.cluster.clone() else {
            return Ok(());
        };
        cluster.release_worker(lease)
    }

    /// Websocket CRDT sync authorized after the shared-state reload under the
    /// cluster lease, avoiding a stale authorization check before reload.
    pub fn cluster_crdt_sync_authorized(
        &mut self,
        connection: &super::Connection,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), ClusterFailure> {
        let outcome = self.cluster_crdt_sync_authorized_with_generation(
            connection,
            page_id,
            state_vector,
            None,
        )?;
        if outcome.reset_required && state_vector.is_some() {
            return Err(ClusterFailure::CrdtOperation(
                "CRDT generation changed; resynchronize the page".into(),
            ));
        }
        Ok((outcome.update, outcome.state_vector))
    }

    /// Authorized WebSocket CRDT sync with checkpoint generation metadata
    /// (spec 563).
    pub fn cluster_crdt_sync_authorized_with_generation(
        &mut self,
        connection: &super::Connection,
        page_id: &str,
        state_vector: Option<&[u8]>,
        known_generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, ClusterFailure> {
        if !connection.has(crate::server::Capability::ReadContent) {
            return Err(ClusterFailure::CrdtOperation(
                "read content capability is required".into(),
            ));
        }
        let Some(cluster) = self.cluster.clone() else {
            if !self.can_read_page(connection, page_id) {
                return Err(ClusterFailure::CrdtOperation(
                    "read access to this page is not allowed".into(),
                ));
            }
            return self
                .crdt_sync_with_generation(page_id, state_vector, known_generation)
                .map_err(ClusterFailure::CrdtOperation);
        };
        let lease = self.acquire_cluster_lease(&cluster)?;
        self.prepare_cluster_projection(&cluster, &lease)?;
        if !self.can_read_page(connection, page_id) {
            return Err(ClusterFailure::CrdtOperation(
                "read access to this page is not allowed".into(),
            ));
        }
        self.begin_cluster_write(&cluster, &lease);
        let result = self
            .crdt_sync_with_generation(page_id, state_vector, known_generation)
            .map_err(ClusterFailure::CrdtOperation);
        self.end_cluster_write();
        drop(lease);
        result
    }

    /// WebSocket CRDT sync through the same cluster lease/reload path as an
    /// HTTP mutation, so a socket never reads stale shared state.
    pub fn cluster_crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), ClusterFailure> {
        let outcome = self.cluster_crdt_sync_with_generation(page_id, state_vector, None)?;
        if outcome.reset_required && state_vector.is_some() {
            return Err(ClusterFailure::CrdtOperation(
                "CRDT generation changed; resynchronize the page".into(),
            ));
        }
        Ok((outcome.update, outcome.state_vector))
    }

    /// Cluster CRDT sync with checkpoint generation metadata (spec 563).
    pub fn cluster_crdt_sync_with_generation(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        known_generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, ClusterFailure> {
        let Some(cluster) = self.cluster.clone() else {
            return self
                .crdt_sync_with_generation(page_id, state_vector, known_generation)
                .map_err(ClusterFailure::CrdtOperation);
        };
        let lease = self.acquire_cluster_lease(&cluster)?;
        self.prepare_cluster_projection(&cluster, &lease)?;
        self.begin_cluster_write(&cluster, &lease);
        let result = self
            .crdt_sync_with_generation(page_id, state_vector, known_generation)
            .map_err(ClusterFailure::CrdtOperation);
        self.end_cluster_write();
        drop(lease);
        result
    }

    /// Authorized WebSocket CRDT update under the shared workspace lease,
    /// reload and revision commit path used by clustered HTTP writes.
    pub fn cluster_apply_crdt_update_authorized(
        &mut self,
        connection: &super::Connection,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, ClusterFailure> {
        self.cluster_apply_crdt_update_authorized_with_generation(
            connection, page_id, update, actor, None,
        )
        .map(|outcome| outcome.update)
    }

    /// Authorized CRDT update with checkpoint generation metadata (spec 563).
    pub fn cluster_apply_crdt_update_authorized_with_generation(
        &mut self,
        connection: &super::Connection,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, ClusterFailure> {
        if !connection.has(crate::server::Capability::UpdateContent) {
            return Err(ClusterFailure::CrdtOperation(
                "update content capability is required".into(),
            ));
        }
        let Some(cluster) = self.cluster.clone() else {
            if !self.can_write_page(connection, page_id) {
                return Err(ClusterFailure::CrdtOperation(
                    "write access to this page is not allowed".into(),
                ));
            }
            return self
                .apply_crdt_update_with_generation(page_id, update, actor, generation)
                .map_err(ClusterFailure::CrdtOperation);
        };
        let lease = self.acquire_cluster_lease(&cluster)?;
        self.prepare_cluster_projection(&cluster, &lease)?;
        if !self.can_write_page(connection, page_id) {
            return Err(ClusterFailure::CrdtOperation(
                "write access to this page is not allowed".into(),
            ));
        }
        let result = self.cluster_apply_crdt_update_with_lease(
            &cluster, &lease, page_id, update, actor, generation,
        );
        drop(lease);
        result
    }

    /// WebSocket CRDT update under the shared workspace lease, reload and
    /// revision commit path used by clustered HTTP writes.
    pub fn cluster_apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, ClusterFailure> {
        self.cluster_apply_crdt_update_with_generation(page_id, update, actor, None)
            .map(|outcome| outcome.update)
    }

    /// Cluster CRDT update with checkpoint generation metadata (spec 563).
    pub fn cluster_apply_crdt_update_with_generation(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, ClusterFailure> {
        let Some(cluster) = self.cluster.clone() else {
            return self
                .apply_crdt_update_with_generation(page_id, update, actor, generation)
                .map_err(ClusterFailure::CrdtOperation);
        };
        let lease = self.acquire_cluster_lease(&cluster)?;
        self.prepare_cluster_projection(&cluster, &lease)?;
        let result = self.cluster_apply_crdt_update_with_lease(
            &cluster, &lease, page_id, update, actor, generation,
        );
        drop(lease);
        result
    }

    fn cluster_apply_crdt_update_with_lease(
        &mut self,
        cluster: &ClusterWiring,
        lease: &WorkspaceLease,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, ClusterFailure> {
        self.begin_cluster_write(cluster, lease);
        let result = (|| {
            let fingerprint =
                ClusterMutationIdentity::fingerprint("websocket-crdt", page_id, update);
            let identity = ClusterMutationIdentity {
                id: format!("crdt-{fingerprint}"),
                member_id: actor.to_string(),
                fingerprint,
            };
            if self.cluster_mutation_outcome(&identity)?.is_some() {
                return Ok(crate::server::crdt::CrdtUpdateOutcome {
                    update: update.to_vec(),
                    generation: self.crdt.generation(page_id).unwrap_or(0),
                    reset_required: false,
                    workspace_revision: self.workspace.version,
                    base_revision_digest: self.workspace.revision_digest.clone(),
                    workspace_revision_digest: self.workspace.revision_digest.clone(),
                });
            }
            let before = self.workspace.version;
            let (outcome, _) = self.with_cluster_mutation(Some(identity), 0, |server| {
                server.apply_crdt_update_with_generation(page_id, update, actor, generation)
            });
            let outcome = outcome.map_err(ClusterFailure::CrdtOperation)?;
            if self.workspace.version > before {
                self.mirror_cluster_revision(cluster, lease);
            }
            Ok(outcome)
        })();
        self.end_cluster_write();
        result
    }
}

fn require_document<T>(
    result: io::Result<Option<T>>,
    document: ClusterDocument,
) -> Result<T, ClusterFailure> {
    match result {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(ClusterFailure::StateUnavailable {
            document,
            source: None,
        }),
        Err(source) => Err(ClusterFailure::StateUnavailable {
            document,
            source: Some(source),
        }),
    }
}
