//! Route adapters: version dispatch and the transport implementations.

use super::realtime;
use super::{ApiRequest, ApiResponse, CollabTransport, RequestTransport, WorkspaceServer};

pub(crate) mod capabilities;
mod pipeline;
mod policy;
mod v1;
mod v2;

/// A shared revision guard waits for another node's in-flight request.
const CLUSTER_LEASE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

impl RequestTransport for WorkspaceServer {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        let Some(cluster) = self.cluster.clone() else {
            return self.dispatch_request(request);
        };
        let workspace_id = self.workspace.settings.id.clone();
        let lease = match cluster.revision().acquire(
            &workspace_id,
            cluster.node_id(),
            CLUSTER_LEASE_TIMEOUT,
        ) {
            Ok(lease) => lease,
            Err(error) => {
                let body = serde_json::to_string(&super::Envelope::<()>::err(format!(
                    "workspace coordination unavailable: {error}"
                )))
                .unwrap_or_default();
                return ApiResponse {
                    status: 503,
                    body,
                    request_id: None,
                };
            }
        };
        if let Err(error) = self.sync_cluster_state() {
            return cluster_unavailable(&error);
        }
        if let Err(error) = self.cluster_pull_events() {
            return cluster_unavailable(&error);
        }
        let before = self.workspace.version;
        let response = self.dispatch_request(request);
        if (200..300).contains(&response.status) && self.workspace.version != before {
            if let Err(error) =
                cluster
                    .revision()
                    .commit(&workspace_id, cluster.node_id(), self.workspace.version)
            {
                return cluster_unavailable(&format!("workspace revision commit failed: {error}"));
            }
        }
        drop(lease);
        response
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
    fn dispatch_request(&mut self, request: &ApiRequest) -> ApiResponse {
        if request.path.starts_with("/api/v2") {
            self.handle_v2(request)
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

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        WorkspaceServer::apply_crdt_update(self, page_id, update, actor)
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
