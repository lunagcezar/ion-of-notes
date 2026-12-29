//! Pending verification code lifecycle and device confirmations.
use super::*;
fn verification_code_credential_key(
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
) -> String {
    format!("{VERIFICATION_CODE_PREFIX}:{workspace_id}:{member_id}:{challenge_id}")
}

/// Index identifiers only. Failed deletes remain discoverable on the next refresh.
pub fn reconcile_verification_codes(
    store: &dyn CredentialStore,
    workspace: &str,
    member: &str,
    pending: &[DeviceVerificationChallenge],
) -> io::Result<()> {
    let slot = format!("ion-e2ee-code-index:{workspace}:{member}");
    let old = store.get(&slot)?;
    let ids: Vec<String> = old
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let current = load_active_device_id(store, workspace, member)?;
    let live: Vec<_> = pending
        .iter()
        .filter(|c| {
            current.as_deref() == Some(&c.initiator_device_id)
                && c.workspace_id == workspace
                && c.member_id == member
                && c.completed_at.is_none()
        })
        .map(|c| c.challenge_id.clone())
        .collect();
    for id in &ids {
        if !live.contains(id) {
            delete_verification_code(store, workspace, member, id)?;
        }
    }
    if ids != live {
        if live.is_empty() {
            store.delete(&slot)?;
        } else {
            store.set(&slot, &serde_json::to_string(&live)?)?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Comparison {
    code: String,
    target: String,
    public_key: String,
}

fn comparison(
    store: &dyn CredentialStore,
    workspace: &str,
    member: &str,
    id: &str,
) -> io::Result<Option<Comparison>> {
    let data = store.get(&verification_code_credential_key(workspace, member, id))?;
    data.map(|v| serde_json::from_str(&v).map_err(io::Error::other))
        .transpose()
}

/// Return only the display code, keeping the intended recipient pinned locally.
pub fn load_verification_code(
    store: &dyn CredentialStore,
    workspace: &str,
    member: &str,
    id: &str,
) -> io::Result<Option<String>> {
    Ok(comparison(store, workspace, member, id)?.map(|record| record.code))
}

fn delete_verification_code(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
) -> io::Result<()> {
    store.delete(&verification_code_credential_key(
        workspace_id,
        member_id,
        challenge_id,
    ))
}

fn load_identity_for_unlock(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
) -> Result<DeviceIdentity, String> {
    let device_id = load_active_device_id(store, workspace_id, member_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "No trusted device is available on this device.".to_string())?;
    load_device_identity(store, workspace_id, member_id, &device_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "This device identity is not available.".to_string())
}

/// Start a code-confirmed verification from the active trusted device to a
/// pending device of the same member. Returns the challenge and the local code
/// that the initiator UI must display to the user.
pub fn start_device_verification<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    target_device_id: &str,
    store: &dyn CredentialStore,
) -> Result<(DeviceVerificationChallenge, String), String> {
    let initiator = load_identity_for_unlock(store, workspace_id, member_id)?;
    let target = client
        .list_e2ee_devices_v2()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|device| {
            device.workspace_id == workspace_id
                && device.member_id == member_id
                && device.device_id == target_device_id
        })
        .ok_or_else(|| "The target device is not enrolled.".to_string())?;
    if target.revoked_at.is_some() {
        return Err("The target device is revoked.".to_string());
    }
    if target.trusted_at.is_some() {
        return Err("The target device is already trusted.".to_string());
    }
    let code = generate_device_verification_code().map_err(|error| error.to_string())?;
    let challenge_id = format!("verification-{}", uuid::Uuid::new_v4().simple());
    let code_envelope = seal_device_verification_code(
        &target.hpke_key,
        workspace_id,
        member_id,
        &challenge_id,
        &initiator.device_id,
        target_device_id,
        &code,
    )
    .map_err(|error| error.to_string())?;
    let payload = device_verification_create_payload(
        workspace_id,
        member_id,
        &challenge_id,
        &initiator.device_id,
        target_device_id,
        &code_envelope,
    );
    let signature = initiator
        .sign(&payload)
        .map_err(|error| error.to_string())?;
    let mut pending = client
        .list_e2ee_verifications_v2()
        .map_err(|e| e.to_string())?;
    reconcile_verification_codes(store, workspace_id, member_id, &pending)
        .map_err(|e| e.to_string())?;
    let challenge = client
        .create_e2ee_verification_v2(&DeviceVerificationCreateInput {
            challenge_id,
            initiator_device_id: initiator.device_id.clone(),
            target_device_id: target_device_id.to_string(),
            code_envelope,
            signature,
        })
        .map_err(|error| error.to_string())?;
    pending.retain(|c| {
        c.initiator_device_id != initiator.device_id || c.target_device_id != target_device_id
    });
    pending.push(challenge.clone());
    reconcile_verification_codes(store, workspace_id, member_id, &pending)
        .map_err(|e| e.to_string())?;
    let record = Comparison {
        code: code.clone(),
        target: target.device_id,
        public_key: target.hpke_key,
    };
    store
        .set(
            &verification_code_credential_key(workspace_id, member_id, &challenge.challenge_id),
            &serde_json::to_string(&record).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    Ok((challenge, code))
}

/// Acknowledge an incoming verification challenge as the target device.
pub fn ack_e2ee_verification<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    store: &dyn CredentialStore,
) -> Result<DeviceVerificationChallenge, String> {
    let identity = load_identity_for_unlock(store, workspace_id, member_id)?;
    let challenges = client
        .list_e2ee_verifications_v2()
        .map_err(|error| error.to_string())?;
    let challenge = challenges
        .into_iter()
        .find(|challenge| challenge.challenge_id == challenge_id)
        .ok_or_else(|| "The verification challenge is no longer available.".to_string())?;
    if challenge.target_device_id != identity.device_id {
        return Err("This verification challenge is for another device.".to_string());
    }
    crate::model::open_device_verification_code(&identity, workspace_id, member_id, &challenge)
        .map_err(|e| e.to_string())?;
    let payload = device_verification_ack_payload(
        workspace_id,
        member_id,
        &challenge.challenge_id,
        &challenge.initiator_device_id,
        &challenge.target_device_id,
    );
    let signature = identity.sign(&payload).map_err(|error| error.to_string())?;
    client
        .ack_e2ee_verification_v2(
            challenge_id,
            &DeviceVerificationConfirmInput {
                device_id: identity.device_id,
                signature,
            },
        )
        .map_err(|error| error.to_string())
}

/// Confirm a target-acknowledged verification challenge as the trusted
/// initiator device, marking the target trusted after both codes matched.
pub fn confirm_e2ee_verification<A: RequestTransport>(
    client: &mut Client<A>,
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    store: &dyn CredentialStore,
) -> Result<DeviceVerificationComplete, String> {
    let identity = load_identity_for_unlock(store, workspace_id, member_id)?;
    let challenges = client
        .list_e2ee_verifications_v2()
        .map_err(|error| error.to_string())?;
    let challenge = challenges
        .into_iter()
        .find(|challenge| challenge.challenge_id == challenge_id)
        .ok_or_else(|| "The verification challenge is no longer available.".to_string())?;
    if challenge.initiator_device_id != identity.device_id {
        return Err("This verification challenge was started by another device.".to_string());
    }
    if challenge.target_confirmed_at.is_none() {
        return Err("The other device has not confirmed the code yet.".to_string());
    }
    let pinned = comparison(store, workspace_id, member_id, challenge_id)
        .map_err(|e| e.to_string())?
        .ok_or("Restart verification on this device.")?;
    if pinned.target != challenge.target_device_id
        || challenge.workspace_id != workspace_id
        || challenge.member_id != member_id
    {
        return Err("Verification recipient changed.".into());
    }
    let key = load_workspace_key(store, workspace_id).map_err(|error| error.to_string())?;
    let key_envelope = if let Some(key) = key {
        let aad = crate::model::device_content_key_aad(workspace_id, member_id, &pinned.target);
        Some(
            crate::model::hpke_seal(&pinned.public_key, key.as_bytes(), &aad)
                .map_err(|error| error.to_string())?,
        )
    } else {
        let devices = client
            .list_e2ee_devices_v2()
            .map_err(|error| error.to_string())?;
        let initiator = devices
            .iter()
            .find(|device| {
                device.workspace_id == workspace_id
                    && device.member_id == member_id
                    && device.device_id == identity.device_id
                    && device.is_trusted()
            })
            .ok_or("The verifying device is no longer trusted.")?;
        if initiator.key_envelope.is_some() {
            return Err("Unlock this workspace before confirming.".into());
        }
        None
    };
    let mut delivery = crate::model::DeviceConfirmation {
        confirmation: DeviceVerificationConfirmInput {
            device_id: identity.device_id.clone(),
            signature: String::new(),
        },
        key_envelope,
    };
    delivery.confirmation.signature = identity
        .sign(&delivery.payload(&challenge).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let complete = client
        .confirm_with_envelope(challenge_id, &delivery)
        .map_err(|e| e.to_string())?;
    delete_verification_code(store, workspace_id, member_id, challenge_id)
        .map_err(|error| error.to_string())?;
    Ok(complete)
}

/// Copy only the public enrollment. Repeating a request reuses this profile's identity.
pub fn pairing_request(
    store: &dyn CredentialStore,
    workspace: &str,
    member: &str,
) -> Result<String, String> {
    let identity =
        match load_active_device_identity(store, workspace, member).map_err(|e| e.to_string())? {
            Some(identity) => identity,
            None => {
                let id = format!("desktop-{}", uuid::Uuid::new_v4().simple());
                let identity = DeviceIdentity::generate(workspace, member, &id, "Desktop")
                    .map_err(|e| e.to_string())?;
                store_device_identity(store, &identity).map_err(|e| e.to_string())?;
                store_active_device_id(store, workspace, member, &id).map_err(|e| e.to_string())?;
                identity
            }
        };
    serde_json::to_string(&identity.enrollment(None).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

/// Approve enrollment only. The separate two-screen confirmation establishes trust.
pub fn approve_pairing<A: RequestTransport>(
    client: &mut Client<A>,
    store: &dyn CredentialStore,
    workspace: &str,
    member: &str,
    request: &str,
) -> Result<crate::model::DeviceRecord, String> {
    use crate::model::{
        DeviceEnrollmentInput, device_approval_payload, verify_device_self_enrollment,
    };
    let mut input: DeviceEnrollmentInput =
        serde_json::from_str(request).map_err(|_| "Invalid pairing request.")?;
    if input.approved_by.is_some()
        || input.approval_signature.is_some()
        || input.key_envelope.is_some()
    {
        return Err("Expected an unapproved pairing request.".into());
    }
    verify_device_self_enrollment(&input, workspace, member).map_err(|e| e.to_string())?;
    let approver = load_identity_for_unlock(store, workspace, member)?;
    let payload = device_approval_payload(
        workspace,
        member,
        &approver.device_id,
        &input.device_id,
        &input.signing_key,
        &input.hpke_key,
    );
    input.approval_signature = Some(approver.sign(&payload).map_err(|e| e.to_string())?);
    input.approved_by = Some(approver.device_id);
    client
        .enroll_e2ee_device_v2(&input)
        .map_err(|e| e.to_string())
}
