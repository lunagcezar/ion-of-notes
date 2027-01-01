//! REST CRDT sync routes used by remote clients.

use super::super::authorization::ResourceAccess;
use super::super::contract::CODE_VALIDATION_ERROR;
use super::super::error::{HandlerError, HandlerResult, body, fail, ok};
use super::super::response::{json, v2_error};
use super::super::{
    ApiRequest, ApiResponse, Connection, CrdtSyncInput, CrdtSyncOutput, CrdtUpdateInput,
    CrdtUpdateOutput, Envelope, Method, WorkspaceServer,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

impl WorkspaceServer {
    /// REST CRDT routes used by remote clients (the desktop can also use the
    /// in-process methods directly).
    pub(in crate::server) fn handle_v2_crdt(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path == "/api/v2/crdt/sync" && request.method == Method::Post {
            let input: CrdtSyncInput = body(request)?;
            ensure_crdt_access(self, connection, &input.page_id, ResourceAccess::Read)?;
            let state_vector = match input.state_vector {
                Some(value) => match BASE64.decode(value) {
                    Ok(bytes) => Some(bytes),
                    Err(error) => {
                        return fail(v2_error(
                            400,
                            CODE_VALIDATION_ERROR,
                            format!("invalid state_vector: {error}"),
                            request_id,
                            None,
                        ));
                    }
                },
                None => None,
            };
            return match self.crdt_sync_with_generation(
                &input.page_id,
                state_vector.as_deref(),
                input.generation,
            ) {
                Ok(outcome) => ok(json(
                    200,
                    Envelope::ok(CrdtSyncOutput {
                        update: BASE64.encode(outcome.update),
                        state_vector: BASE64.encode(outcome.state_vector),
                        generation: outcome.generation,
                        reset_required: outcome.reset_required,
                    }),
                )),
                Err(message) => fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    message,
                    request_id,
                    None,
                )),
            };
        }
        if path == "/api/v2/crdt/update" && request.method == Method::Post {
            let input: CrdtUpdateInput = body(request)?;
            ensure_crdt_access(self, connection, &input.page_id, ResourceAccess::Write)?;
            let update = match BASE64.decode(input.update) {
                Ok(bytes) => bytes,
                Err(error) => {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        format!("invalid update: {error}"),
                        request_id,
                        None,
                    ));
                }
            };
            let actor = connection.member_id.clone();
            return match self.apply_crdt_update_with_generation(
                &input.page_id,
                &update,
                &actor,
                input.generation,
            ) {
                Ok(outcome) => ok(json(
                    200,
                    Envelope::ok(CrdtUpdateOutput {
                        update: BASE64.encode(outcome.update),
                        generation: outcome.generation,
                        reset_required: outcome.reset_required,
                        workspace_revision: outcome.workspace_revision,
                        base_revision_digest: outcome.base_revision_digest.clone(),
                        workspace_revision_digest: outcome.workspace_revision_digest.clone(),
                    }),
                )),
                Err(message) => fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    message,
                    request_id,
                    None,
                )),
            };
        }
        Ok(None)
    }
}

fn ensure_crdt_access(
    server: &WorkspaceServer,
    connection: &Connection,
    page_id: &str,
    access: ResourceAccess,
) -> Result<(), HandlerError> {
    if server.can_access_resource(connection, Some(page_id), access) {
        return Ok(());
    }
    let required = match access {
        ResourceAccess::Read => "read",
        ResourceAccess::Write => "write",
    };
    Err(HandlerError::restricted(
        format!("{required} access to this page is not allowed"),
        page_id,
        required,
    ))
}
