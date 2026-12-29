//! v2 adapters for the page, workspace and sharing use cases.

use super::super::authorization::ResourceAccess;
use super::super::error::{HandlerError, HandlerResult, body, ok};
use super::super::response::{json, query_value};
use super::super::usecases::{
    self, UseCaseError, create_page, delete_page, get_page, invite_member, issue_invite,
    replace_workspace, set_share,
};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::collab::MemberDraft;
use crate::model::{
    DeviceEnrollmentInput, DeviceRecord, DeviceRevocationInput, DeviceVerificationChallenge,
    DeviceVerificationComplete, DeviceVerificationConfirmInput, DeviceVerificationCreateInput,
    E2eeModeInput, EncryptedAttachmentInput, EncryptedAttachmentRecord, EncryptedE2eePage,
    EncryptedE2eePageInput, EncryptedRecoveryInput, EncryptedSyncPage, EncryptedSyncUpdate,
    EncryptedVault, EncryptedVaultInput, Page, PageDraft, SyncHead, Workspace,
    WorkspaceContentMode, now_iso, recovery_record, verify_device_approval,
    verify_device_revocation, verify_device_self_enrollment, verify_device_verification_ack,
    verify_device_verification_confirm, verify_device_verification_create, verify_sync_update,
};

impl WorkspaceServer {
    /// v2 shared routes that are not cursor-paginated lists.
    pub(in crate::server) fn handle_v2_shared(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        match (request.method, path) {
            (Method::Get, "/api/v2/e2ee/vault") => {
                let Some(vault) = self.collab.encrypted_vault.clone() else {
                    return Err(HandlerError::not_found("encrypted vault is not configured"));
                };
                ok(json(200, Envelope::ok(vault)))
            }
            (Method::Put, "/api/v2/e2ee/vault") => {
                let input: EncryptedVaultInput = body(request)?;
                input
                    .envelope
                    .validate_structure()
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let vault = EncryptedVault {
                    envelope: input.envelope,
                    updated_at: now_iso(),
                    updated_by: connection.member_id.clone(),
                };
                let mut candidate = self.collab.clone();
                candidate.encrypted_vault = Some(vault.clone());
                let event = self.access_changed_event("encrypted vault updated");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok(vault)))
            }
            (Method::Delete, "/api/v2/e2ee/vault") => {
                if self.collab.encrypted_vault.is_none() {
                    return Err(HandlerError::not_found("encrypted vault is not configured"));
                }
                let mut candidate = self.collab.clone();
                candidate.encrypted_vault = None;
                let event = self.access_changed_event("encrypted vault removed");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok("deleted".to_string())))
            }
            (Method::Get, "/api/v2/e2ee/devices") => {
                ok(json(200, Envelope::ok(self.collab.e2ee_devices.clone())))
            }
            (Method::Post, "/api/v2/e2ee/devices") => {
                let input: DeviceEnrollmentInput = body(request)?;
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                if self
                    .collab
                    .e2ee_devices
                    .iter()
                    .any(|device| device.device_id == input.device_id)
                {
                    return Err(HandlerError::new(
                        409,
                        crate::server::contract::CODE_CONFLICT,
                        "device id is already enrolled",
                    ));
                }
                verify_device_self_enrollment(&input, &workspace_id, &member_id)
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let active_same_member: Vec<DeviceRecord> = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .filter(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.revoked_at.is_none()
                    })
                    .cloned()
                    .collect();
                if active_same_member.len() >= 64 {
                    return Err(HandlerError::validation(
                        "too many active devices for this member",
                    ));
                }
                if input.approval_signature.is_some() && input.approved_by.is_none() {
                    return Err(HandlerError::validation(
                        "approval_signature requires approved_by",
                    ));
                }
                if active_same_member.is_empty() && input.approved_by.is_none() {
                    // First device of this member: self-signature is sufficient.
                } else {
                    let approver_id = input.approved_by.as_deref().ok_or_else(|| {
                        HandlerError::validation(
                            "enrolling another device requires approval by an active device",
                        )
                    })?;
                    let approver = active_same_member
                        .iter()
                        .find(|device| device.device_id == approver_id)
                        .ok_or_else(|| {
                            HandlerError::validation(
                                "approver is not an active device of this member",
                            )
                        })?;
                    verify_device_approval(&input, &workspace_id, &member_id, approver)
                        .map_err(|error| HandlerError::validation(error.to_string()))?;
                }
                let first_device = active_same_member.is_empty();
                let record = DeviceRecord {
                    workspace_id: workspace_id.clone(),
                    member_id: member_id.clone(),
                    device_id: input.device_id.clone(),
                    label: input.label.clone(),
                    signing_key: input.signing_key.clone(),
                    hpke_key: input.hpke_key.clone(),
                    created_at: now_iso(),
                    self_signature: input.self_signature.clone(),
                    approved_by: input.approved_by.clone(),
                    approval_signature: input.approval_signature.clone(),
                    revoked_at: None,
                    revoked_by: None,
                    revocation_signature: None,
                    key_envelope: input.key_envelope.clone(),
                    trusted_at: first_device.then(now_iso),
                    trusted_by: first_device.then(|| input.device_id.clone()),
                };
                let mut candidate = self.collab.clone();
                candidate.e2ee_devices.push(record.clone());
                let event = self.access_changed_event("e2ee device enrolled");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(201, Envelope::ok(record)))
            }
            (Method::Delete, _) if path.starts_with("/api/v2/e2ee/devices/") => {
                let target_id = path.trim_start_matches("/api/v2/e2ee/devices/");
                if target_id.is_empty() || target_id.contains('/') {
                    return Ok(None);
                }
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                let target = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == target_id
                    })
                    .cloned()
                    .ok_or_else(|| HandlerError::not_found("device not found"))?;
                let input: DeviceRevocationInput = body(request)?;
                let signed_by = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == input.signed_by
                            && device.revoked_at.is_none()
                    })
                    .cloned()
                    .ok_or_else(|| {
                        HandlerError::validation("revoking device is not active for this member")
                    })?;
                verify_device_revocation(
                    &workspace_id,
                    &member_id,
                    &target,
                    &signed_by,
                    &input.signature,
                )
                .map_err(|error| HandlerError::validation(error.to_string()))?;
                let mut candidate = self.collab.clone();
                let revoked = candidate
                    .e2ee_devices
                    .iter_mut()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == target_id
                    })
                    .expect("target device exists in candidate");
                revoked.revoked_at = Some(now_iso());
                revoked.revoked_by = Some(input.signed_by.clone());
                revoked.revocation_signature = Some(input.signature.clone());
                let record = revoked.clone();
                candidate.e2ee_verifications.retain(|c| {
                    c.completed_at.is_some()
                        || (c.initiator_device_id != target_id && c.target_device_id != target_id)
                });
                let event = self.access_changed_event("e2ee device revoked");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Get, "/api/v2/e2ee/verifications") => {
                let workspace_id = &self.workspace.settings.id;
                let member_id = &connection.member_id;
                let pending: Vec<DeviceVerificationChallenge> = self
                    .collab
                    .e2ee_verifications
                    .iter()
                    .filter(|challenge| {
                        challenge.workspace_id == *workspace_id
                            && challenge.member_id == *member_id
                            && challenge.completed_at.is_none()
                    })
                    .cloned()
                    .collect();
                ok(json(200, Envelope::ok(pending)))
            }
            (Method::Post, "/api/v2/e2ee/verifications") => {
                let input: DeviceVerificationCreateInput = body(request)?;
                input
                    .code_envelope
                    .validate_structure()
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                if self.collab.e2ee_verifications.iter().any(|challenge| {
                    challenge.workspace_id == workspace_id
                        && challenge.challenge_id == input.challenge_id
                }) {
                    return Err(HandlerError::new(
                        409,
                        crate::server::contract::CODE_CONFLICT,
                        "verification challenge id already exists",
                    ));
                }
                let initiator = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == input.initiator_device_id
                    })
                    .cloned()
                    .ok_or_else(|| HandlerError::validation("initiator device is not enrolled"))?;
                if !initiator.is_trusted() {
                    return Err(HandlerError::validation("initiator device is not trusted"));
                }
                let target = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == input.target_device_id
                    })
                    .cloned()
                    .ok_or_else(|| HandlerError::validation("target device is not enrolled"))?;
                if target.revoked_at.is_some() {
                    return Err(HandlerError::validation("target device is revoked"));
                }
                if target.trusted_at.is_some() {
                    return Err(HandlerError::validation("target device is already trusted"));
                }
                if target.device_id == initiator.device_id {
                    return Err(HandlerError::validation("a device cannot verify itself"));
                }
                verify_device_verification_create(&input, &workspace_id, &member_id, &initiator)
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let mut candidate = self.collab.clone();
                candidate.e2ee_verifications.retain(|challenge| {
                    !(challenge.completed_at.is_none()
                        && challenge.workspace_id == workspace_id
                        && challenge.member_id == member_id
                        && challenge.initiator_device_id == input.initiator_device_id
                        && challenge.target_device_id == input.target_device_id)
                });
                let pending_count = candidate
                    .e2ee_verifications
                    .iter()
                    .filter(|challenge| {
                        challenge.workspace_id == workspace_id
                            && challenge.member_id == member_id
                            && challenge.completed_at.is_none()
                    })
                    .count();
                if pending_count >= 32 {
                    return Err(HandlerError::validation(
                        "too many pending device verifications",
                    ));
                }
                let challenge = DeviceVerificationChallenge {
                    challenge_id: input.challenge_id,
                    workspace_id,
                    member_id,
                    initiator_device_id: input.initiator_device_id,
                    target_device_id: input.target_device_id,
                    code_envelope: input.code_envelope,
                    created_at: now_iso(),
                    target_confirmed_at: None,
                    initiator_confirmed_at: None,
                    completed_at: None,
                };
                candidate.e2ee_verifications.push(challenge.clone());
                let event = self.access_changed_event("e2ee device verification created");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(201, Envelope::ok(challenge)))
            }
            (Method::Post, path)
                if path.starts_with("/api/v2/e2ee/verifications/") && path.ends_with("/ack") =>
            {
                let challenge_id = path
                    .trim_start_matches("/api/v2/e2ee/verifications/")
                    .trim_end_matches("/ack");
                if challenge_id.is_empty() || challenge_id.contains('/') {
                    return Ok(None);
                }
                let input: DeviceVerificationConfirmInput = body(request)?;
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                let mut candidate = self.collab.clone();
                let index = candidate
                    .e2ee_verifications
                    .iter()
                    .position(|challenge| {
                        challenge.workspace_id == workspace_id
                            && challenge.member_id == member_id
                            && challenge.challenge_id == challenge_id
                    })
                    .ok_or_else(|| HandlerError::not_found("verification challenge not found"))?;
                let challenge = candidate.e2ee_verifications[index].clone();
                if challenge.completed_at.is_some() {
                    return Err(HandlerError::new(
                        409,
                        crate::server::contract::CODE_CONFLICT,
                        "verification challenge is already completed",
                    ));
                }
                let target = candidate
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == challenge.target_device_id
                    })
                    .cloned()
                    .ok_or_else(|| HandlerError::validation("target device is not enrolled"))?;
                if target.revoked_at.is_some() {
                    return Err(HandlerError::validation("target device is revoked"));
                }
                verify_device_verification_ack(
                    &input,
                    &workspace_id,
                    &member_id,
                    &challenge,
                    &target,
                )
                .map_err(|error| HandlerError::validation(error.to_string()))?;
                if candidate.e2ee_verifications[index]
                    .target_confirmed_at
                    .is_none()
                {
                    candidate.e2ee_verifications[index].target_confirmed_at = Some(now_iso());
                }
                let record = candidate.e2ee_verifications[index].clone();
                let event = self.access_changed_event("e2ee device verification acknowledged");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Post, path)
                if path.starts_with("/api/v2/e2ee/verifications/")
                    && path.ends_with("/confirm") =>
            {
                let challenge_id = path
                    .trim_start_matches("/api/v2/e2ee/verifications/")
                    .trim_end_matches("/confirm");
                if challenge_id.is_empty() || challenge_id.contains('/') {
                    return Ok(None);
                }
                let input: DeviceVerificationConfirmInput = body(request)?;
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                let mut candidate = self.collab.clone();
                let index = candidate
                    .e2ee_verifications
                    .iter()
                    .position(|challenge| {
                        challenge.workspace_id == workspace_id
                            && challenge.member_id == member_id
                            && challenge.challenge_id == challenge_id
                    })
                    .ok_or_else(|| HandlerError::not_found("verification challenge not found"))?;
                let challenge = candidate.e2ee_verifications[index].clone();
                let initiator = candidate
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == challenge.initiator_device_id
                    })
                    .cloned()
                    .ok_or_else(|| HandlerError::validation("initiator device is not enrolled"))?;
                if !initiator.is_trusted() {
                    return Err(HandlerError::validation("initiator device is not trusted"));
                }
                verify_device_verification_confirm(
                    &input,
                    &workspace_id,
                    &member_id,
                    &challenge,
                    &initiator,
                )
                .map_err(|error| HandlerError::validation(error.to_string()))?;
                let target_index = candidate
                    .e2ee_devices
                    .iter()
                    .position(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == challenge.target_device_id
                    })
                    .ok_or_else(|| HandlerError::validation("target device is not enrolled"))?;
                if candidate.e2ee_devices[target_index].revoked_at.is_some() {
                    return Err(HandlerError::validation("target device is revoked"));
                }
                if challenge.completed_at.is_none() {
                    if challenge.target_confirmed_at.is_none() {
                        return Err(HandlerError::validation(
                            "target device has not confirmed the verification code",
                        ));
                    }
                    let completed = now_iso();
                    candidate.e2ee_verifications[index].completed_at = Some(completed.clone());
                    candidate.e2ee_verifications[index].initiator_confirmed_at =
                        Some(completed.clone());
                    candidate.e2ee_devices[target_index].trusted_at = Some(completed);
                    candidate.e2ee_devices[target_index].trusted_by =
                        Some(challenge.initiator_device_id.clone());
                    let event = self.access_changed_event("e2ee device verification completed");
                    self.commit_collab_candidate(candidate, event)
                        .map_err(|error| HandlerError::internal(error.to_string()))?;
                }
                let complete = DeviceVerificationComplete {
                    challenge: self.collab.e2ee_verifications[index].clone(),
                    device: self.collab.e2ee_devices[target_index].clone(),
                };
                ok(json(200, Envelope::ok(complete)))
            }
            (Method::Get, "/api/v2/e2ee/recovery") => {
                let Some(record) = self.collab.e2ee_recovery.clone() else {
                    return Err(HandlerError::not_found(
                        "encrypted recovery record is not configured",
                    ));
                };
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Put, "/api/v2/e2ee/recovery") => {
                let input: EncryptedRecoveryInput = body(request)?;
                input
                    .envelope
                    .validate_structure()
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let record = recovery_record(input.envelope, &connection.member_id);
                let mut candidate = self.collab.clone();
                candidate.e2ee_recovery = Some(record.clone());
                let event = self.access_changed_event("encrypted recovery record updated");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Delete, "/api/v2/e2ee/recovery") => {
                if self.collab.e2ee_recovery.is_none() {
                    return Err(HandlerError::not_found(
                        "encrypted recovery record is not configured",
                    ));
                }
                let mut candidate = self.collab.clone();
                candidate.e2ee_recovery = None;
                let event = self.access_changed_event("encrypted recovery record removed");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok("deleted".to_string())))
            }
            (Method::Get, "/api/v2/e2ee/attachments") => {
                require_e2ee_workspace(self)?;
                let attachments: Vec<EncryptedAttachmentRecord> = self
                    .collab
                    .e2ee_attachments
                    .values()
                    .filter(|record| attachment_readable(self, connection, record))
                    .cloned()
                    .collect();
                ok(json(200, Envelope::ok(attachments)))
            }
            (method, _) if path.starts_with("/api/v2/e2ee/attachments/") => {
                let rest = path.trim_start_matches("/api/v2/e2ee/attachments/");
                if rest.is_empty() {
                    return Ok(None);
                }
                require_e2ee_workspace(self)?;
                if let Some((attachment_id, index)) = rest.split_once("/chunks/") {
                    if method != Method::Get || attachment_id.contains('/') || index.contains('/') {
                        return Ok(None);
                    }
                    let Some(record) = self.collab.e2ee_attachments.get(attachment_id) else {
                        return Err(HandlerError::not_found("encrypted attachment not found"));
                    };
                    if !attachment_readable(self, connection, record) {
                        return Err(HandlerError::restricted(
                            "read access to this encrypted attachment is not allowed",
                            record.page_id.as_deref().unwrap_or("*"),
                            "read",
                        ));
                    }
                    let index: usize = index.parse().map_err(|_| {
                        HandlerError::validation("attachment chunk index must be an integer")
                    })?;
                    let Some(chunk) = record.encrypted.chunks.get(index) else {
                        return Err(HandlerError::not_found("attachment chunk not found"));
                    };
                    return ok(json(
                        200,
                        Envelope::ok(serde_json::json!({
                            "attachment_id": attachment_id,
                            "index": index,
                            "chunk": chunk,
                            "chunk_count": record.encrypted.chunks.len(),
                        })),
                    ));
                }
                if rest.contains('/') {
                    return Ok(None);
                }
                let attachment_id = rest;
                match method {
                    Method::Get => {
                        let Some(record) = self.collab.e2ee_attachments.get(attachment_id) else {
                            return Err(HandlerError::not_found("encrypted attachment not found"));
                        };
                        if !attachment_readable(self, connection, record) {
                            return Err(HandlerError::restricted(
                                "read access to this encrypted attachment is not allowed",
                                record.page_id.as_deref().unwrap_or("*"),
                                "read",
                            ));
                        }
                        ok(json(200, Envelope::ok(record.clone())))
                    }
                    Method::Put => {
                        let input: EncryptedAttachmentInput = body(request)?;
                        if let Some(page_id) = input.page_id.as_deref() {
                            if !self.can_write_page(connection, page_id) {
                                return Err(HandlerError::restricted(
                                    "write access to this encrypted attachment page is not allowed",
                                    page_id,
                                    "write",
                                ));
                            }
                        } else if !self.is_owner(connection) {
                            return Err(HandlerError::restricted(
                                "workspace-level encrypted attachments require owner access",
                                "*",
                                "write",
                            ));
                        }
                        if let Some(existing) = self.collab.e2ee_attachments.get(attachment_id)
                            && !attachment_writable(self, connection, existing)
                        {
                            return Err(HandlerError::restricted(
                                "write access to the existing encrypted attachment is not allowed",
                                existing.page_id.as_deref().unwrap_or("*"),
                                "write",
                            ));
                        }
                        input
                            .encrypted
                            .validate_structure()
                            .map_err(|error| HandlerError::validation(error.to_string()))?;
                        let current_revision = self
                            .collab
                            .e2ee_attachments
                            .get(attachment_id)
                            .map(|record| record.revision)
                            .unwrap_or(0);
                        if let Some(expected) = input.expected_revision
                            && expected != current_revision
                        {
                            return Err(HandlerError::new(
                                409,
                                crate::server::contract::CODE_CONFLICT,
                                format!(
                                    "expected attachment revision {expected}, current is {current_revision}"
                                ),
                            ));
                        }
                        let record = EncryptedAttachmentRecord {
                            attachment_id: attachment_id.to_string(),
                            page_id: input.page_id,
                            encrypted: input.encrypted,
                            revision: current_revision.saturating_add(1),
                            updated_at: now_iso(),
                            updated_by: connection.member_id.clone(),
                        };
                        let mut candidate = self.collab.clone();
                        candidate
                            .e2ee_attachments
                            .insert(attachment_id.to_string(), record.clone());
                        let event = self.access_changed_event("encrypted attachment updated");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        ok(json(200, Envelope::ok(record)))
                    }
                    Method::Delete => {
                        let Some(existing) = self.collab.e2ee_attachments.get(attachment_id) else {
                            return Err(HandlerError::not_found("encrypted attachment not found"));
                        };
                        if !attachment_writable(self, connection, existing) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted attachment is not allowed",
                                existing.page_id.as_deref().unwrap_or("*"),
                                "write",
                            ));
                        }
                        let mut candidate = self.collab.clone();
                        candidate.e2ee_attachments.remove(attachment_id);
                        let event = self.access_changed_event("encrypted attachment deleted");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        ok(json(200, Envelope::ok("deleted".to_string())))
                    }
                    _ => Ok(None),
                }
            }
            (Method::Get, "/api/v2/e2ee/mode") => ok(json(
                200,
                Envelope::ok(serde_json::json!({
                    "mode": self.workspace.settings.content_mode.as_str()
                })),
            )),
            (Method::Put, "/api/v2/e2ee/mode") => {
                let input: E2eeModeInput = body(request)?;
                if input.mode == self.workspace.settings.content_mode {
                    return ok(json(
                        200,
                        Envelope::ok(serde_json::json!({
                            "mode": input.mode.as_str()
                        })),
                    ));
                }
                match input.mode {
                    WorkspaceContentMode::E2ee => {
                        if !self.workspace.pages.is_empty()
                            || !self.collab.versions.is_empty()
                            || !self.collab.e2ee_pages.is_empty()
                            || !self.workspace.comments.is_empty()
                            || !self.workspace.file_uploads.is_empty()
                            || !self.workspace.databases.is_empty()
                            || !self.workspace.assets.is_empty()
                        {
                            return Err(HandlerError::validation(
                                "workspace content must be empty before enabling E2EE mode",
                            ));
                        }
                    }
                    WorkspaceContentMode::Conventional => {
                        if !self.collab.e2ee_pages.is_empty() {
                            return Err(HandlerError::validation(
                                "delete encrypted pages before switching to conventional mode",
                            ));
                        }
                    }
                }
                let previous = self.workspace.settings.content_mode;
                self.workspace.settings.content_mode = input.mode;
                self.workspace.version = self.workspace.version.wrapping_add(1);
                if let Err(error) = self.write(crate::collab::ChangeOp::Update, "__e2ee_mode__") {
                    self.workspace.settings.content_mode = previous;
                    self.workspace.version = self.workspace.version.wrapping_sub(1);
                    return Err(HandlerError::internal(error.to_string()));
                }
                ok(json(
                    200,
                    Envelope::ok(serde_json::json!({
                        "mode": input.mode.as_str()
                    })),
                ))
            }
            (Method::Get, "/api/v2/e2ee/pages") => {
                require_e2ee_workspace(self)?;
                let pages: Vec<EncryptedE2eePage> = self
                    .collab
                    .e2ee_pages
                    .values()
                    .filter(|page| self.can_read_page(connection, &page.page_id))
                    .cloned()
                    .collect();
                ok(json(200, Envelope::ok(pages)))
            }
            (method, _) if path.starts_with("/api/v2/e2ee/pages/") && path.ends_with("/sync") => {
                let rest = path.trim_start_matches("/api/v2/e2ee/pages/");
                let Some(page_id) = rest.strip_suffix("/sync") else {
                    return Ok(None);
                };
                if page_id.is_empty() || page_id.contains('/') {
                    return Ok(None);
                }
                require_e2ee_workspace(self)?;
                match method {
                    Method::Get => {
                        if !self.can_read_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "read access to this encrypted page sync log is not allowed",
                                page_id,
                                "read",
                            ));
                        }
                        let since_value = query_value(query, "since");
                        let since = if since_value.is_empty() {
                            0
                        } else {
                            since_value.parse::<u64>().map_err(|_| {
                                HandlerError::validation("since must be a non-negative integer")
                            })?
                        };
                        let all = self
                            .collab
                            .e2ee_sync
                            .get(page_id)
                            .cloned()
                            .unwrap_or_default();
                        let head = all.last().map(|entry| SyncHead {
                            workspace_id: self.workspace.settings.id.clone(),
                            page_id: page_id.to_string(),
                            seq: entry.seq,
                            entry_hash: entry.entry_hash.clone(),
                        });
                        let entries = all.into_iter().filter(|entry| entry.seq >= since).collect();
                        ok(json(200, Envelope::ok(EncryptedSyncPage { entries, head })))
                    }
                    Method::Post => {
                        if !self.can_write_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted page sync log is not allowed",
                                page_id,
                                "write",
                            ));
                        }
                        let update: EncryptedSyncUpdate = body(request)?;
                        if update.page_id != page_id {
                            return Err(HandlerError::validation(
                                "sync update page_id does not match the route",
                            ));
                        }
                        let workspace_id = self.workspace.settings.id.clone();
                        let device = self
                            .collab
                            .e2ee_devices
                            .iter()
                            .find(|device| {
                                device.workspace_id == workspace_id
                                    && device.device_id == update.author_device_id
                                    && device.member_id == connection.member_id
                                    && device.revoked_at.is_none()
                            })
                            .cloned()
                            .ok_or_else(|| {
                                HandlerError::validation(
                                    "author device is not active for this member",
                                )
                            })?;
                        let existing = self
                            .collab
                            .e2ee_sync
                            .get(page_id)
                            .cloned()
                            .unwrap_or_default();
                        let expected_seq = existing.len() as u64;
                        if update.seq != expected_seq {
                            return Err(HandlerError::new(
                                409,
                                crate::server::contract::CODE_CONFLICT,
                                format!(
                                    "expected sync sequence {expected_seq}, got {}",
                                    update.seq
                                ),
                            ));
                        }
                        let expected_previous = existing
                            .last()
                            .map(|entry| entry.entry_hash.clone())
                            .unwrap_or_default();
                        if update.previous_hash != expected_previous {
                            return Err(HandlerError::validation(
                                "sync previous_hash does not match the current chain head",
                            ));
                        }
                        verify_sync_update(&update, &workspace_id, &device.signing_key)
                            .map_err(|error| HandlerError::validation(error.to_string()))?;
                        let mut candidate = self.collab.clone();
                        candidate
                            .e2ee_sync
                            .entry(page_id.to_string())
                            .or_default()
                            .push(update.clone());
                        let event = self.access_changed_event("encrypted sync update appended");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        ok(json(201, Envelope::ok(update)))
                    }
                    _ => Ok(None),
                }
            }
            (method, _) if path.starts_with("/api/v2/e2ee/pages/") => {
                let page_id = path.trim_start_matches("/api/v2/e2ee/pages/");
                if page_id.is_empty() || page_id.contains('/') {
                    return Ok(None);
                }
                require_e2ee_workspace(self)?;
                match method {
                    Method::Get => {
                        if !self.can_read_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "read access to this encrypted page is not allowed",
                                page_id,
                                "read",
                            ));
                        }
                        let Some(page) = self.collab.e2ee_pages.get(page_id).cloned() else {
                            return Err(HandlerError::not_found("encrypted page not found"));
                        };
                        ok(json(200, Envelope::ok(page)))
                    }
                    Method::Put => {
                        if !self.can_write_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted page is not allowed",
                                page_id,
                                "write",
                            ));
                        }
                        let input: EncryptedE2eePageInput = body(request)?;
                        input
                            .blob
                            .validate_structure()
                            .map_err(|error| HandlerError::validation(error.to_string()))?;
                        let current_revision = self
                            .collab
                            .e2ee_pages
                            .get(page_id)
                            .map(|page| page.revision)
                            .unwrap_or(0);
                        if let Some(expected) = input.expected_revision
                            && expected != current_revision
                        {
                            return Err(HandlerError::new(
                                409,
                                crate::server::contract::CODE_CONFLICT,
                                format!(
                                    "expected encrypted page revision {expected}, current is {current_revision}"
                                ),
                            ));
                        }
                        let record = EncryptedE2eePage {
                            page_id: page_id.to_string(),
                            blob: input.blob,
                            revision: current_revision.saturating_add(1),
                            updated_at: now_iso(),
                            updated_by: connection.member_id.clone(),
                        };
                        let mut candidate = self.collab.clone();
                        candidate
                            .e2ee_pages
                            .insert(page_id.to_string(), record.clone());
                        let event = self.access_changed_event("encrypted page updated");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        self.notify(super::super::events::DomainEvent::PageContentUpdated {
                            page_id: page_id.to_string(),
                        });
                        ok(json(200, Envelope::ok(record)))
                    }
                    Method::Delete => {
                        if !self.can_write_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted page is not allowed",
                                page_id,
                                "write",
                            ));
                        }
                        if !self.collab.e2ee_pages.contains_key(page_id) {
                            return Err(HandlerError::not_found("encrypted page not found"));
                        }
                        let mut candidate = self.collab.clone();
                        candidate.e2ee_pages.remove(page_id);
                        let event = self.access_changed_event("encrypted page deleted");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        ok(json(200, Envelope::ok("deleted".to_string())))
                    }
                    _ => Ok(None),
                }
            }
            (Method::Get, "/api/v2/workspace") => Ok(Some(json(
                200,
                Envelope::ok(self.project_workspace(connection)),
            ))),
            (Method::Post, "/api/v2/realtime/ticket") => {
                let ticket = self.issue_realtime_ticket(connection);
                ok(json(
                    200,
                    Envelope::ok(serde_json::json!({
                        "ticket": ticket,
                        "expires_in": crate::server::REALTIME_TICKET_TTL_SECS,
                    })),
                ))
            }
            (Method::Put, "/api/v2/workspace") => {
                let workspace: Workspace = body(request)?;
                match replace_workspace(self, workspace) {
                    Ok(workspace) => ok(json(200, Envelope::ok(workspace))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, "/api/v2/pages") => {
                let draft: PageDraft = body(request)?;
                if let Some(parent) = draft.parent.as_deref()
                    && !self.can_access_resource(connection, Some(parent), ResourceAccess::Write)
                {
                    return Err(HandlerError::restricted(
                        "write access to the parent page is not allowed",
                        parent,
                        "write",
                    ));
                }
                match create_page(self, draft) {
                    Ok(page) => ok(json(201, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Get, "/api/v2/export") => {
                Ok(Some(json(200, Envelope::ok(usecases::export(self)))))
            }
            (Method::Get, "/api/v2/realtime") => {
                Ok(Some(json(200, Envelope::ok(usecases::realtime_contract()))))
            }
            (Method::Post, "/api/v2/members") => {
                let draft: MemberDraft = body(request)?;
                match invite_member(self, draft) {
                    Ok(member) => ok(json(201, Envelope::ok(member))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, "/api/v2/members/invitations") => {
                let invitation = self.invite_to_workspace(connection, body(request)?)?;
                ok(json(201, Envelope::ok(invitation)))
            }
            (method @ (Method::Patch | Method::Delete), _)
                if path.starts_with("/api/v2/members/") =>
            {
                let id = path.trim_start_matches("/api/v2/members/");
                if id.is_empty() || id.contains('/') {
                    return Ok(None);
                }
                if method == Method::Delete {
                    self.remove_workspace_guest(connection, id)?;
                    return ok(json(200, Envelope::ok("removed")));
                }
                #[derive(serde::Deserialize)]
                struct RoleUpdate {
                    role: crate::collab::Role,
                }
                let input: RoleUpdate = body(request)?;
                let member = self.update_workspace_role(connection, id, input.role)?;
                ok(json(200, Envelope::ok(member)))
            }
            (Method::Post, _) if path.starts_with("/api/v2/members/") => {
                let Some(member_id) = path
                    .strip_prefix("/api/v2/members/")
                    .and_then(|rest| rest.strip_suffix("/invite"))
                else {
                    return Ok(None);
                };
                if member_id.is_empty() || member_id.contains('/') {
                    return Ok(None);
                }
                match issue_invite(self, member_id) {
                    Ok((token, expires_at)) => ok(json(
                        201,
                        Envelope::ok(serde_json::json!({
                            "member_id": member_id,
                            "token": token,
                            "expires_at": expires_at,
                        })),
                    )),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, _) if path.starts_with("/api/v2/pages/") && path.ends_with("/move") => {
                let Some(id) = path
                    .strip_prefix("/api/v2/pages/")
                    .and_then(|rest| rest.strip_suffix("/move"))
                else {
                    return Ok(None);
                };
                if id.is_empty() || id.contains('/') {
                    return Ok(None);
                }
                if !self.can_access_resource(connection, Some(id), ResourceAccess::Write) {
                    return Err(HandlerError::restricted(
                        "write access to this page is not allowed",
                        id,
                        "write",
                    ));
                }
                #[derive(serde::Deserialize)]
                struct MovePageInput {
                    parent: Option<String>,
                }
                let input: MovePageInput = body(request)?;
                if let Some(parent) = input.parent.as_deref()
                    && !self.can_access_resource(connection, Some(parent), ResourceAccess::Write)
                {
                    return Err(HandlerError::restricted(
                        "write access to the destination page is not allowed",
                        parent,
                        "write",
                    ));
                }
                match usecases::move_page(self, id, input.parent.as_deref()) {
                    Ok(page) => ok(json(200, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Put, "/api/v2/shares") => {
                let share: crate::collab::Share = body(request)?;
                match set_share(self, share) {
                    Ok(share) => ok(json(200, Envelope::ok(share))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            _ => self.handle_v2_page(request, path, request_id),
        }
    }

    /// `/api/v2/pages/{id}` and its versions; list routes stay in `lists.rs`.
    fn handle_v2_page(
        &mut self,
        request: &ApiRequest,
        path: &str,
        _request_id: &str,
    ) -> HandlerResult<Option<ApiResponse>> {
        let Some(rest) = path.strip_prefix("/api/v2/pages/") else {
            return Ok(None);
        };
        if rest.is_empty() || rest.contains('/') {
            return Ok(None);
        }
        match request.method {
            Method::Get => match get_page(self, rest) {
                Ok(page) => ok(json(200, Envelope::ok(page))),
                Err(error) => Err(use_case_error(error)),
            },
            Method::Patch => {
                let page: Page = body(request)?;
                match usecases::update_page(self, rest, page) {
                    Ok(page) => ok(json(200, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            Method::Delete => match delete_page(self, rest) {
                Ok(removed) => ok(json(200, Envelope::ok(removed))),
                Err(error) => Err(use_case_error(error)),
            },
            _ => Ok(None),
        }
    }
}

/// Map one application error to the typed handler error.
fn use_case_error(error: UseCaseError) -> HandlerError {
    match error {
        UseCaseError::Invalid(message) => HandlerError::validation(message),
        UseCaseError::NotFound(message) => HandlerError::not_found(message),
        UseCaseError::Storage(message) => HandlerError::internal(message),
    }
}

fn require_e2ee_workspace(server: &WorkspaceServer) -> Result<(), HandlerError> {
    if server.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
        return Err(HandlerError::validation("workspace is not in E2EE mode"));
    }
    Ok(())
}

fn attachment_readable(
    server: &WorkspaceServer,
    connection: &Connection,
    record: &EncryptedAttachmentRecord,
) -> bool {
    match record.page_id.as_deref() {
        Some(page_id) => server.can_read_page(connection, page_id),
        None => server.is_owner(connection),
    }
}

fn attachment_writable(
    server: &WorkspaceServer,
    connection: &Connection,
    record: &EncryptedAttachmentRecord,
) -> bool {
    match record.page_id.as_deref() {
        Some(page_id) => server.can_write_page(connection, page_id),
        None => server.is_owner(connection),
    }
}
