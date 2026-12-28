//! Route adapters: version dispatch and the transport implementations.

use super::realtime;
use super::{ApiRequest, ApiResponse, CollabTransport, RequestTransport, WorkspaceServer};

pub(crate) mod capabilities;
pub mod openapi;
mod pipeline;
mod policy;
mod v1;
mod v2;

impl RequestTransport for WorkspaceServer {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        self.handle_request(request, false)
    }
}

fn cluster_unavailable(error: &str) -> ApiResponse {
    let body = serde_json::to_string(&super::Envelope::<()>::err(format!(
        "workspace coordination unavailable: {error}"
    )))
    .unwrap_or_default();
    ApiResponse {
        status: 503,
        body,
        request_id: None,
    }
}

impl WorkspaceServer {
    /// Dispatch a request whose v2 rate-limit budget was already consumed by
    /// the binary-upload preflight, so the body read cannot charge it twice.
    pub(crate) fn handle_preflighted(&mut self, request: &ApiRequest) -> ApiResponse {
        self.handle_request(request, true)
    }

    fn handle_request(&mut self, request: &ApiRequest, rate_charged: bool) -> ApiResponse {
        let Some(cluster) = self.cluster.clone() else {
            self.reconcile_deferred_membership_recoveries();
            return self.dispatch_request(request, rate_charged);
        };
        let lease = match self.acquire_cluster_lease(&cluster) {
            Ok(lease) => lease,
            Err(error) => return cluster_unavailable(&error.to_string()),
        };
        if let Err(error) = self.prepare_cluster_projection(&cluster, &lease) {
            return cluster_unavailable(&error.to_string());
        }
        self.begin_cluster_write(&cluster, &lease);
        self.reconcile_deferred_membership_recoveries();
        let before = self.workspace.version;
        let response = self.dispatch_request(request, rate_charged);
        if (200..300).contains(&response.status) && self.workspace.version > before {
            self.mirror_cluster_revision(&cluster, &lease);
        }
        self.end_cluster_write();
        drop(lease);
        response
    }

    fn dispatch_request(&mut self, request: &ApiRequest, rate_charged: bool) -> ApiResponse {
        if request.path.starts_with("/api/v2") {
            self.handle_v2_with_rate(request, rate_charged)
        } else {
            self.handle_v1(request)
        }
    }
}

impl CollabTransport for WorkspaceServer {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        WorkspaceServer::crdt_sync(self, page_id, state_vector)
    }

    fn crdt_sync_detailed(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, String> {
        WorkspaceServer::crdt_sync_with_generation(self, page_id, state_vector, generation)
    }

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        WorkspaceServer::apply_crdt_update(self, page_id, update, actor)
    }

    fn apply_crdt_update_detailed(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, String> {
        WorkspaceServer::apply_crdt_update_with_generation(self, page_id, update, actor, generation)
    }

    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<realtime::ServerMessage>> {
        Some(self.realtime.subscribe())
    }

    fn publish_awareness(&mut self, awareness: realtime::Awareness) -> Result<(), String> {
        if let Some(cluster) = self.cluster.clone() {
            self.cluster_publish(crate::cluster::ClusterEvent::Awareness {
                node_id: cluster.node_id().to_string(),
                awareness: awareness.clone(),
            });
        }
        self.realtime.update_awareness(awareness);
        Ok(())
    }
}
