//! Enrollment, revocation and device confirmation routes.
use super::super::error::{HandlerError, HandlerResult, body, ok};
use super::super::response::json;
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::collab::Access;
use crate::model::{
    DeviceEnrollmentInput, DeviceRecord, DeviceRevocationImpact, DeviceRevocationInput,
    DeviceVerificationChallenge, DeviceVerificationComplete, DeviceVerificationConfirmInput,
    DeviceVerificationCreateInput, now_iso, verify_device_approval, verify_device_revocation,
    verify_device_self_enrollment, verify_device_verification_ack,
    verify_device_verification_create,
};
impl WorkspaceServer {
    pub(super) fn handle_device_request(
        &mut self,
        request: &ApiRequest,
        path: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        match (request.method, path) {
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
                        .find(|device| device.device_id == approver_id && device.is_trusted())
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
            (Method::Get, path)
                if path.starts_with("/api/v2/e2ee/devices/")
                    && path.ends_with("/revocation-impact") =>
            {
                let target_id = path
                    .trim_start_matches("/api/v2/e2ee/devices/")
                    .trim_end_matches("/revocation-impact");
                if target_id.is_empty() || target_id.contains('/') {
                    return Ok(None);
                }
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = connection.member_id.clone();
                if !self.collab.e2ee_devices.iter().any(|device| {
                    device.workspace_id == workspace_id
                        && device.member_id == member_id
                        && device.device_id == target_id
                }) {
                    return Err(HandlerError::not_found("device not found"));
                }
                let mut affected_pages = 0;
                let mut auto_updatable_pages = 0;
                let mut pages_losing_last_administrator = Vec::new();
                for (page_id, group) in &self.collab.mls_pages {
                    if !group.devices.contains(target_id) {
                        continue;
                    }
                    affected_pages += 1;
                    let remaining_administrator = group.devices.iter().any(|device_id| {
                        if device_id == target_id {
                            return false;
                        }
                        self.collab
                            .e2ee_devices
                            .iter()
                            .find(|record| {
                                record.workspace_id == workspace_id
                                    && record.device_id == *device_id
                                    && record.is_trusted()
                                    && self
                                        .collab
                                        .members
                                        .iter()
                                        .any(|member| member.id == record.member_id)
                            })
                            .is_some_and(|record| {
                                group.grants.get(&record.member_id) == Some(&Access::Full)
                            })
                    });
                    if remaining_administrator {
                        auto_updatable_pages += 1;
                    } else {
                        pages_losing_last_administrator.push(page_id.clone());
                    }
                }
                ok(json(
                    200,
                    Envelope::ok(DeviceRevocationImpact {
                        device_id: target_id.to_owned(),
                        affected_pages,
                        auto_updatable_pages,
                        pages_losing_last_administrator,
                    }),
                ))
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
                let mls_device = self
                    .collab
                    .mls_pages
                    .values()
                    .any(|group| group.devices.contains(target_id));
                let signed_by = self
                    .collab
                    .e2ee_devices
                    .iter()
                    .find(|device| {
                        device.workspace_id == workspace_id
                            && device.member_id == member_id
                            && device.device_id == input.signed_by
                            && device.revoked_at.is_none()
                            && (!mls_device || device.is_trusted())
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
                let input: crate::model::DeviceConfirmation = body(request)?;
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
                input
                    .verify(&challenge, &initiator)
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
                    if candidate.e2ee_devices[target_index].is_trusted() {
                        return Err(HandlerError::validation("Device was already verified."));
                    }
                    if let Some(envelope) = input.key_envelope {
                        candidate.e2ee_devices[target_index].key_envelope = Some(envelope);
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
            _ => Ok(None),
        }
    }
}
