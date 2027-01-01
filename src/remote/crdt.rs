use super::*;
use crate::lock::LockExt;

impl CollabTransport for RemoteRest {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        let outcome = self.crdt_sync_detailed(page_id, state_vector, None)?;
        if outcome.reset_required && state_vector.is_some() {
            return Err("CRDT generation changed; resynchronize the page".to_string());
        }
        Ok((outcome.update, outcome.state_vector))
    }

    fn crdt_sync_detailed(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, String> {
        let output: CrdtSyncOutput = self.post_json(
            "/api/v2/crdt/sync",
            &CrdtSyncInput {
                page_id: page_id.to_string(),
                state_vector: state_vector.map(|bytes| BASE64.encode(bytes)),
                generation,
            },
        )?;
        let update = BASE64
            .decode(output.update)
            .map_err(|error| error.to_string())?;
        let vector = BASE64
            .decode(output.state_vector)
            .map_err(|error| error.to_string())?;
        Ok(crate::server::crdt::CrdtSyncOutcome {
            update,
            state_vector: vector,
            generation: output.generation,
            reset_required: output.reset_required,
        })
    }

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        self.apply_crdt_update_detailed(page_id, update, actor, None)
            .map(|outcome| outcome.update)
    }

    fn apply_crdt_update_detailed(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, String> {
        let output: CrdtUpdateOutput = self.post_json(
            "/api/v2/crdt/update",
            &CrdtUpdateInput {
                page_id: page_id.to_string(),
                update: BASE64.encode(update),
                actor: Some(actor.to_string()),
                generation,
            },
        )?;
        Ok(crate::server::crdt::CrdtUpdateOutcome {
            update: BASE64
                .decode(output.update)
                .map_err(|error| error.to_string())?,
            generation: output.generation,
            reset_required: output.reset_required,
            workspace_revision: output.workspace_revision,
            base_revision_digest: output.base_revision_digest,
            workspace_revision_digest: output.workspace_revision_digest,
        })
    }

    fn subscribe_realtime(&self) -> Option<broadcast::Receiver<ServerMessage>> {
        None
    }

    fn publish_awareness(&mut self, _awareness: Awareness) -> Result<(), String> {
        Ok(())
    }
}

impl CollabTransport for RemoteApi {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        self.rest.crdt_sync(page_id, state_vector)
    }

    fn crdt_sync_detailed(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, String> {
        self.rest
            .crdt_sync_detailed(page_id, state_vector, generation)
    }

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        self.rest.apply_crdt_update(page_id, update, actor)
    }

    fn apply_crdt_update_detailed(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, String> {
        self.rest
            .apply_crdt_update_detailed(page_id, update, actor, generation)
    }

    fn subscribe_realtime(&self) -> Option<broadcast::Receiver<ServerMessage>> {
        self.realtime_rx.lock_or_log().take()
    }

    fn publish_awareness(&mut self, awareness: Awareness) -> Result<(), String> {
        self.pending_awareness.record(awareness);
        match self.ws_tx.try_send(WsCommand::Awareness) {
            Ok(()) | Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => Ok(()),
            // The worker may be reconnecting. The latest cursor stays in the
            // pending slot and is flushed on the next connection.
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => Ok(()),
        }
    }
}
