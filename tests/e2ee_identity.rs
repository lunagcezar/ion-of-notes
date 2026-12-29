//! End-to-end identity, device enrollment, HPKE and recovery tests (spec 605).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use common::{data, v2_request};
use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
use ion_of_notes::e2ee::{delete_device_identity, load_device_identity, store_device_identity};
use ion_of_notes::model::{
    DeviceEnrollmentInput, DeviceIdentity, DeviceRecord, DeviceRevocationInput, EncryptedEnvelope,
    EncryptedRecoveryInput, EncryptedRecoveryRecord, Workspace, decrypt_recovery_bundle,
    encrypt_recovery_bundle, generate_recovery_key, hpke_open, hpke_seal, verify_device_revocation,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

#[test]
fn device_identity_signs_enrollments_and_hpke_roundtrips() {
    let alice = DeviceIdentity::generate("workspace-e2ee", "m-alice", "device-1", "Laptop")
        .expect("generate alice device");
    let bob = DeviceIdentity::generate("workspace-e2ee", "m-alice", "device-2", "Phone")
        .expect("generate bob device");
    assert_ne!(
        alice.signing_public_key().unwrap(),
        bob.signing_public_key().unwrap()
    );
    let alice_public = alice.signing_public_key().unwrap();
    let hpke_public = alice.hpke_public_key().to_string();
    let payload = b"ion-of-notes integrity check";
    let signature = alice.sign(payload).unwrap();
    DeviceIdentity::verify_signature(&alice_public, payload, &signature).expect("valid signature");
    assert!(DeviceIdentity::verify_signature(&alice_public, b"tampered", &signature).is_err());
    assert!(
        DeviceIdentity::verify_signature(&bob.signing_public_key().unwrap(), payload, &signature)
            .is_err()
    );

    let first = alice.enrollment(None).expect("first enrollment");
    assert!(first.self_signature.len() > 20);
    assert!(first.approved_by.is_none());
    verify_device_enrollment_self(&first, "workspace-e2ee", "m-alice").unwrap();

    let second = bob.enrollment(Some(&alice)).expect("approved enrollment");
    let approver = DeviceRecord {
        workspace_id: "workspace-e2ee".into(),
        member_id: "m-alice".into(),
        device_id: "device-1".into(),
        label: "Laptop".into(),
        signing_key: alice_public.clone(),
        hpke_key: hpke_public.clone(),
        created_at: "2026-12-28T00:00:00Z".into(),
        self_signature: first.self_signature.clone(),
        approved_by: None,
        approval_signature: None,
        revoked_at: None,
        revoked_by: None,
        revocation_signature: None,
        key_envelope: None,
        trusted_at: Some("2026-12-28T00:00:00Z".into()),
        trusted_by: Some("device-1".into()),
    };
    assert_eq!(second.approved_by.as_deref(), Some("device-1"));
    let approval = DeviceEnrollmentInput {
        device_id: second.device_id.clone(),
        label: second.label.clone(),
        signing_key: second.signing_key.clone(),
        hpke_key: second.hpke_key.clone(),
        self_signature: second.self_signature.clone(),
        approved_by: second.approved_by.clone(),
        approval_signature: second.approval_signature.clone(),
        key_envelope: second.key_envelope.clone(),
    };
    ion_of_notes::model::verify_device_approval(&approval, "workspace-e2ee", "m-alice", &approver)
        .expect("approval verifies");

    let envelope = hpke_seal(
        &hpke_public,
        b"workspace root key bytes",
        b"ion-of-notes:aad",
    )
    .expect("hpke seal");
    let serialized = serde_json::to_string(&envelope).unwrap();
    assert!(!serialized.contains("workspace root key bytes"));
    let opened =
        hpke_open(alice.private_hpke_key(), &envelope, b"ion-of-notes:aad").expect("hpke open");
    assert_eq!(opened, b"workspace root key bytes");
    assert!(alice.open_hpke(&envelope, b"ion-of-notes:aad").is_ok());
    assert!(bob.open_hpke(&envelope, b"ion-of-notes:aad").is_err());
    assert!(hpke_open(alice.private_hpke_key(), &envelope, b"different aad").is_err());
    let mut tampered = envelope.clone();
    let mut bytes = BASE64.decode(&tampered.ciphertext).unwrap();
    bytes[0] ^= 1;
    tampered.ciphertext = BASE64.encode(bytes);
    assert!(hpke_open(alice.private_hpke_key(), &tampered, b"ion-of-notes:aad").is_err());
}

fn verify_device_enrollment_self(
    input: &DeviceEnrollmentInput,
    workspace_id: &str,
    member_id: &str,
) -> Result<(), ion_of_notes::model::CryptoError> {
    ion_of_notes::model::verify_device_self_enrollment(input, workspace_id, member_id)
}

#[test]
fn recovery_key_wraps_an_encrypted_bundle_and_binds_member() {
    let key = generate_recovery_key().unwrap();
    let other = generate_recovery_key().unwrap();
    assert_ne!(key, other);
    assert!(key.len() >= 40);
    let payload = br#"{"page":"secret recovery data"}"#;
    let envelope = encrypt_recovery_bundle(&key, "workspace-recovery", "m-owner", payload).unwrap();
    let serialized = serde_json::to_string(&envelope).unwrap();
    assert!(!serialized.contains("secret recovery data"));
    assert!(!serialized.contains(&key));
    let opened = decrypt_recovery_bundle(&key, &envelope, "workspace-recovery", "m-owner")
        .expect("decrypt recovery bundle");
    assert_eq!(opened, payload);
    assert!(decrypt_recovery_bundle(&other, &envelope, "workspace-recovery", "m-owner").is_err());
    assert!(decrypt_recovery_bundle(&key, &envelope, "workspace-recovery", "m-other").is_err());
}

#[test]
fn device_identity_is_stored_in_the_credential_store_and_deleted() {
    let store = MemoryCredentialStore::default();
    let identity =
        DeviceIdentity::generate("workspace-store", "m-owner", "device-store", "Workstation")
            .unwrap();
    assert!(
        load_device_identity(&store, "workspace-store", "m-owner", "device-store")
            .unwrap()
            .is_none()
    );
    store_device_identity(&store, &identity).unwrap();
    let loaded = load_device_identity(&store, "workspace-store", "m-owner", "device-store")
        .unwrap()
        .expect("stored identity");
    assert_eq!(
        loaded.signing_public_key().unwrap(),
        identity.signing_public_key().unwrap()
    );
    assert_eq!(loaded.hpke_public_key(), identity.hpke_public_key());
    let credential_key =
        ion_of_notes::e2ee::device_credential_key("workspace-store", "m-owner", "device-store");
    let stored = store.get(&credential_key).unwrap().unwrap();
    assert!(stored.contains("hpke_private_key"));
    assert!(!stored.is_empty());
    delete_device_identity(&store, "workspace-store", "m-owner", "device-store").unwrap();
    assert!(
        load_device_identity(&store, "workspace-store", "m-owner", "device-store")
            .unwrap()
            .is_none()
    );
}

#[test]
fn server_enforces_device_self_proof_and_trusted_device_approval() {
    let mut workspace = Workspace::seed("e2ee server");
    workspace.settings.id = "workspace-server".into();
    let mut server = WorkspaceServer::new(workspace);
    let first_identity =
        DeviceIdentity::generate("workspace-server", "m-owner", "device-one", "Laptop").unwrap();
    let first = first_identity.enrollment(None).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&first).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let stored_first: DeviceRecord = data(&response);
    assert_eq!(stored_first.device_id, "device-one");
    assert!(!response.body.contains("private"));
    let devices = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/devices", None));
    assert_eq!(devices.status, 200);
    let listed: Vec<DeviceRecord> = data(&devices);
    assert_eq!(listed.len(), 1);

    let mut bad = first.clone();
    bad.device_id = "device-bad".into();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&bad).unwrap()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);

    let duplicate = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&first).unwrap()),
    ));
    assert_eq!(duplicate.status, 409, "{}", duplicate.body);

    let second_identity =
        DeviceIdentity::generate("workspace-server", "m-owner", "device-two", "Phone").unwrap();
    let mut unapproved = second_identity.enrollment(None).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&unapproved).unwrap()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);

    unapproved = second_identity.enrollment(Some(&first_identity)).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&unapproved).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let stored_second: DeviceRecord = data(&response);
    assert_eq!(stored_second.approved_by.as_deref(), Some("device-one"));

    let bogus_revocation = DeviceRevocationInput {
        signed_by: "device-one".into(),
        signature: BASE64.encode([0u8; 64]),
    };
    let rejected = server.handle(&v2_request(
        Method::Delete,
        "/api/v2/e2ee/devices/device-two",
        Some(serde_json::to_string(&bogus_revocation).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);

    let revocation_payload = ion_of_notes::model::device_revocation_payload(
        "workspace-server",
        "m-owner",
        "device-two",
        "device-one",
    );
    let signature = first_identity.sign(&revocation_payload).unwrap();
    verify_device_revocation(
        "workspace-server",
        "m-owner",
        &stored_second,
        &stored_first,
        &signature,
    )
    .unwrap();
    let revocation = DeviceRevocationInput {
        signed_by: "device-one".into(),
        signature,
    };
    let revoked = server.handle(&v2_request(
        Method::Delete,
        "/api/v2/e2ee/devices/device-two",
        Some(serde_json::to_string(&revocation).unwrap()),
    ));
    assert_eq!(revoked.status, 200, "{}", revoked.body);
    let revoked_record: DeviceRecord = data(&revoked);
    assert!(revoked_record.revoked_at.is_some());
    assert_eq!(revoked_record.revoked_by.as_deref(), Some("device-one"));
    let devices = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/devices", None));
    assert_eq!(devices.status, 200);
    let listed: Vec<DeviceRecord> = data(&devices);
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .find(|device| device.device_id == "device-two")
            .unwrap()
            .revoked_at
            .is_some()
    );
}

#[test]
fn server_recovery_endpoint_stores_only_an_opaque_envelope() {
    let mut workspace = Workspace::seed("e2ee recovery server");
    workspace.settings.id = "workspace-server-recovery".into();
    let mut server = WorkspaceServer::new(workspace);
    let key = generate_recovery_key().unwrap();
    let envelope = encrypt_recovery_bundle(
        &key,
        "workspace-server-recovery",
        "m-owner",
        b"PLAINTEXT_RECOVERY_PAYLOAD",
    )
    .unwrap();
    let input = EncryptedRecoveryInput {
        envelope: envelope.clone(),
    };
    let response = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/recovery",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(!response.body.contains("PLAINTEXT_RECOVERY_PAYLOAD"));
    let stored: EncryptedRecoveryRecord = data(&response);
    assert_eq!(stored.envelope, envelope);
    assert_eq!(stored.updated_by, "m-owner");
    let fetched = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/recovery", None));
    assert_eq!(fetched.status, 200);
    let fetched: EncryptedRecoveryRecord = data(&fetched);
    assert_eq!(fetched.envelope, envelope);
    let invalid = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/recovery",
        Some(
            serde_json::json!({
                "envelope": {
                    "version": 1,
                    "kdf": envelope.kdf,
                    "nonce": "bad",
                    "ciphertext": envelope.ciphertext
                }
            })
            .to_string(),
        ),
    ));
    assert_eq!(invalid.status, 400, "{}", invalid.body);
    let deleted = server.handle(&v2_request(Method::Delete, "/api/v2/e2ee/recovery", None));
    assert_eq!(deleted.status, 200);
    let missing = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/recovery", None));
    assert_eq!(missing.status, 404);
    let _ = EncryptedEnvelope::encrypt("unused", b"x", b"y");
}

#[test]
fn trusted_device_envelope_unlocks_across_lock_and_restart() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_workspace_key, lock_e2ee_workspace,
        unlock_e2ee_workspace_with_device,
    };
    use ion_of_notes::model::WorkspaceContentMode;

    let mut workspace = Workspace::default();
    workspace.name = "Restartable E2EE".into();
    workspace.settings.id = "ws-device-restart".into();
    let store = MemoryCredentialStore::default();
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(&mut client, "ws-device-restart", "m-owner", &store)
        .expect("initialize E2EE workspace");
    let (workspace_state, collab_state) = {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        assert_eq!(
            server.workspace.settings.content_mode,
            WorkspaceContentMode::E2ee
        );
        let device = server
            .collab
            .e2ee_devices
            .iter()
            .find(|device| device.device_id == setup.device_id)
            .expect("enrolled desktop device");
        assert!(
            device.key_envelope.is_some(),
            "trusted device must carry a sealed content-key envelope"
        );
        let serialized = serde_json::to_string(device).unwrap();
        assert!(!serialized.contains(&setup.content_key));
        assert!(!serialized.contains(&setup.recovery_key));
        (server.workspace.clone(), server.collab.clone())
    };

    lock_e2ee_workspace(&store, "ws-device-restart").unwrap();
    assert!(
        load_workspace_key(&store, "ws-device-restart")
            .unwrap()
            .is_none()
    );
    drop(client);

    let mut restarted = WorkspaceServer::new(workspace_state);
    restarted.collab = collab_state;
    let mut client = Client::new(DesktopApi::Local(Box::new(restarted)));
    let unlocked =
        unlock_e2ee_workspace_with_device(&mut client, "ws-device-restart", "m-owner", &store)
            .expect("trusted device unlocks without recovery key");
    assert_eq!(unlocked.content_key, setup.content_key);
    assert_eq!(
        unlocked.device_id.as_deref(),
        Some(setup.device_id.as_str())
    );
    assert_eq!(
        load_workspace_key(&store, "ws-device-restart")
            .unwrap()
            .as_deref(),
        Some(setup.content_key.as_str())
    );

    lock_e2ee_workspace(&store, "ws-device-restart").unwrap();
    {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        let device = server
            .collab
            .e2ee_devices
            .iter_mut()
            .find(|device| device.device_id == setup.device_id)
            .unwrap();
        let envelope = device.key_envelope.as_mut().unwrap();
        let mut bytes = BASE64.decode(&envelope.ciphertext).unwrap();
        bytes[0] ^= 0x40;
        envelope.ciphertext = BASE64.encode(bytes);
    }
    assert!(
        unlock_e2ee_workspace_with_device(&mut client, "ws-device-restart", "m-owner", &store)
            .is_err(),
        "tampered device envelope must fail closed"
    );

    {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        let device = server
            .collab
            .e2ee_devices
            .iter_mut()
            .find(|device| device.device_id == setup.device_id)
            .unwrap();
        device.revoked_at = Some("2026-12-29T00:00:00Z".into());
    }
    assert!(
        unlock_e2ee_workspace_with_device(&mut client, "ws-device-restart", "m-owner", &store)
            .is_err(),
        "revoked device must not unwrap the workspace key"
    );
    let recovered = ion_of_notes::e2ee::unlock_e2ee_workspace(
        &mut client,
        "ws-device-restart",
        "m-owner",
        &setup.recovery_key,
        &store,
    )
    .expect("recovery key remains the fallback");
    assert_eq!(recovered.content_key, setup.content_key);
}

#[test]
fn device_content_key_envelope_is_bound_to_the_device() {
    let content_key = ion_of_notes::model::generate_content_key().unwrap();
    let alice = DeviceIdentity::generate("ws-device-key", "m-alice", "device-a", "Laptop").unwrap();
    let bob = DeviceIdentity::generate("ws-device-key", "m-alice", "device-b", "Phone").unwrap();
    let sealed = alice.seal_content_key(&content_key).unwrap();
    let serialized = serde_json::to_string(&sealed).unwrap();
    assert!(!serialized.contains(&content_key));
    assert_eq!(alice.open_content_key(&sealed).unwrap(), content_key);
    assert!(bob.open_content_key(&sealed).is_err());
}

#[test]
fn server_validates_and_stores_a_device_key_envelope() {
    use ion_of_notes::model::{HpkeEnvelope, generate_content_key};

    let mut workspace = Workspace::default();
    workspace.name = "Device envelope".into();
    workspace.settings.id = "ws-device-envelope".into();
    let mut server = WorkspaceServer::new(workspace);
    let identity =
        DeviceIdentity::generate("ws-device-envelope", "m-owner", "device-1", "Laptop").unwrap();
    let content_key = generate_content_key().unwrap();
    let mut enrollment = identity.enrollment(None).unwrap();
    enrollment.key_envelope = Some(identity.seal_content_key(&content_key).unwrap());
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let stored: DeviceRecord = data(&response);
    assert_eq!(stored.key_envelope, enrollment.key_envelope);
    assert!(!response.body.contains(&content_key));

    let mut second_workspace = Workspace::default();
    second_workspace.name = "Invalid envelope".into();
    second_workspace.settings.id = "ws-device-envelope-invalid".into();
    let mut second_server = WorkspaceServer::new(second_workspace);
    let identity = DeviceIdentity::generate(
        "ws-device-envelope-invalid",
        "m-owner",
        "device-1",
        "Laptop",
    )
    .unwrap();
    let mut invalid = identity.enrollment(None).unwrap();
    invalid.key_envelope = Some(HpkeEnvelope {
        version: 9,
        kem: "bad".into(),
        kdf: "bad".into(),
        aead: "bad".into(),
        encapsulated_key: "bad".into(),
        ciphertext: "bad".into(),
    });
    let rejected = second_server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&invalid).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);
}

#[test]
fn verification_challenge_requires_both_device_confirmations_before_trust() {
    use ion_of_notes::model::{
        DeviceVerificationChallenge, DeviceVerificationComplete, DeviceVerificationConfirmInput,
        DeviceVerificationCreateInput, device_verification_ack_payload,
        device_verification_confirm_payload, device_verification_create_payload,
        generate_device_verification_code, open_device_verification_code,
        seal_device_verification_code,
    };

    let mut workspace = Workspace::default();
    workspace.name = "Verification challenge".into();
    workspace.settings.id = "ws-verification".into();
    let mut server = WorkspaceServer::new(workspace);
    let first =
        DeviceIdentity::generate("ws-verification", "m-owner", "device-one", "Laptop").unwrap();
    let first_enrollment = first.enrollment(None).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&first_enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let first_record: DeviceRecord = data(&response);
    assert!(
        first_record.is_trusted(),
        "first device is trusted immediately"
    );

    let second =
        DeviceIdentity::generate("ws-verification", "m-owner", "device-two", "Phone").unwrap();
    let second_enrollment = second.enrollment(Some(&first)).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&second_enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let second_record: DeviceRecord = data(&response);
    assert!(!second_record.is_trusted(), "new device needs verification");

    let code = generate_device_verification_code().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|ch| ch.is_ascii_digit()));

    let challenge_id = "challenge-one";
    let first_to_second = seal_device_verification_code(
        &second_record.hpke_key,
        "ws-verification",
        "m-owner",
        challenge_id,
        "device-one",
        "device-two",
        &code,
    )
    .unwrap();
    let untrusted_payload = device_verification_create_payload(
        "ws-verification",
        "m-owner",
        "challenge-untrusted",
        "device-two",
        "device-one",
        &first_to_second,
    );
    let untrusted = DeviceVerificationCreateInput {
        challenge_id: "challenge-untrusted".into(),
        initiator_device_id: "device-two".into(),
        target_device_id: "device-one".into(),
        code_envelope: first_to_second.clone(),
        signature: second.sign(&untrusted_payload).unwrap(),
    };
    let rejected = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/verifications",
        Some(serde_json::to_string(&untrusted).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);

    let create_payload = device_verification_create_payload(
        "ws-verification",
        "m-owner",
        challenge_id,
        "device-one",
        "device-two",
        &first_to_second,
    );
    let create = DeviceVerificationCreateInput {
        challenge_id: challenge_id.into(),
        initiator_device_id: "device-one".into(),
        target_device_id: "device-two".into(),
        code_envelope: first_to_second,
        signature: first.sign(&create_payload).unwrap(),
    };
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/verifications",
        Some(serde_json::to_string(&create).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    assert!(!response.body.contains("\"code\":"));
    let challenge: DeviceVerificationChallenge = data(&response);
    assert!(challenge.target_confirmed_at.is_none());
    assert!(challenge.completed_at.is_none());

    let listed = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/verifications", None));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let pending: Vec<DeviceVerificationChallenge> = data(&listed);
    assert_eq!(pending.len(), 1);
    assert_eq!(
        open_device_verification_code(&second, "ws-verification", "m-owner", &pending[0]).unwrap(),
        code
    );
    assert!(
        open_device_verification_code(&first, "ws-verification", "m-owner", &pending[0]).is_err()
    );

    let premature_signature = first
        .sign(&device_verification_confirm_payload(
            "ws-verification",
            "m-owner",
            challenge_id,
            "device-one",
            "device-two",
        ))
        .unwrap();
    let premature = DeviceVerificationConfirmInput {
        device_id: "device-one".into(),
        signature: premature_signature.clone(),
    };
    let rejected = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/e2ee/verifications/{challenge_id}/confirm"),
        Some(serde_json::to_string(&premature).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);

    let ack_signature = second
        .sign(&device_verification_ack_payload(
            "ws-verification",
            "m-owner",
            challenge_id,
            "device-one",
            "device-two",
        ))
        .unwrap();
    let bad_ack = DeviceVerificationConfirmInput {
        device_id: "device-two".into(),
        signature: first
            .sign(&device_verification_ack_payload(
                "ws-verification",
                "m-owner",
                challenge_id,
                "device-one",
                "device-two",
            ))
            .unwrap(),
    };
    let rejected = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/e2ee/verifications/{challenge_id}/ack"),
        Some(serde_json::to_string(&bad_ack).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);
    let ack = DeviceVerificationConfirmInput {
        device_id: "device-two".into(),
        signature: ack_signature,
    };
    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/e2ee/verifications/{challenge_id}/ack"),
        Some(serde_json::to_string(&ack).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let acked: DeviceVerificationChallenge = data(&response);
    assert!(acked.target_confirmed_at.is_some());
    assert!(acked.completed_at.is_none());

    let devices = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/devices", None));
    let records: Vec<DeviceRecord> = data(&devices);
    assert!(
        !records
            .iter()
            .find(|record| record.device_id == "device-two")
            .unwrap()
            .is_trusted()
    );

    let confirmed = DeviceVerificationConfirmInput {
        device_id: "device-one".into(),
        signature: premature_signature,
    };
    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/e2ee/verifications/{challenge_id}/confirm"),
        Some(serde_json::to_string(&confirmed).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let complete: DeviceVerificationComplete = data(&response);
    assert!(complete.challenge.completed_at.is_some());
    assert_eq!(complete.device.device_id, "device-two");
    assert!(complete.device.is_trusted());
    assert_eq!(complete.device.trusted_by.as_deref(), Some("device-one"));
    let listed = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/verifications", None));
    let pending: Vec<DeviceVerificationChallenge> = data(&listed);
    assert!(pending.is_empty());
}

#[test]
fn interrupted_setup_resumes_after_enrollment() {
    use ion_of_notes::{client::Client, e2ee::*};
    use std::{
        io,
        sync::atomic::{AtomicBool, Ordering},
    };
    #[derive(Default)]
    struct Interrupted(MemoryCredentialStore, AtomicBool);
    impl CredentialStore for Interrupted {
        fn set(&self, k: &str, v: &str) -> io::Result<()> {
            if k == workspace_key_credential_key("resume") && !self.1.swap(true, Ordering::SeqCst) {
                return Err(io::Error::other("interrupted"));
            }
            self.0.set(k, v)
        }
        fn get(&self, k: &str) -> io::Result<Option<String>> {
            self.0.get(k)
        }
        fn delete(&self, k: &str) -> io::Result<()> {
            self.0.delete(k)
        }
    }
    let mut w = Workspace::default();
    w.settings.id = "resume".into();
    let mut c = Client::new(WorkspaceServer::new(w));
    let store = Interrupted::default();
    assert!(initialize_e2ee_workspace(&mut c, "resume", "m-owner", &store).is_err());
    let original = c.get_e2ee_recovery_v2().unwrap();
    let setup = initialize_e2ee_workspace(&mut c, "resume", "m-owner", &store).unwrap();
    assert_eq!(c.list_e2ee_devices_v2().unwrap().len(), 1);
    assert_eq!(original, c.get_e2ee_recovery_v2().unwrap());
    assert_eq!(
        unlock_e2ee_workspace(&mut c, "resume", "m-owner", &setup.recovery_key, &store)
            .unwrap()
            .content_key,
        setup.content_key
    );
}

#[test]
fn old_directory_recovers_only_original_enrollment() {
    use ion_of_notes::{client::Client, collab::CollabState, e2ee::*};
    let mut w = Workspace::default();
    w.settings.id = "legacy".into();
    let mut c = Client::new(WorkspaceServer::new(w));
    let store = MemoryCredentialStore::default();
    let setup = initialize_e2ee_workspace(&mut c, "legacy", "m-owner", &store).unwrap();
    let first = load_active_device_identity(&store, "legacy", "m-owner")
        .unwrap()
        .unwrap();
    let other = DeviceIdentity::generate("legacy", "m-owner", "second", "Tablet").unwrap();
    c.enroll_e2ee_device_v2(
        &other
            .enrollment_with_content_key(Some(&first), &setup.content_key)
            .unwrap(),
    )
    .unwrap();
    let mut value = serde_json::to_value(&c.api().collab).unwrap();
    for d in value["e2ee_devices"].as_array_mut().unwrap() {
        d.as_object_mut().unwrap().remove("trusted_at");
        d.as_object_mut().unwrap().remove("trusted_by");
    }
    let upgraded: CollabState = serde_json::from_value(value.clone()).unwrap();
    assert!(upgraded.e2ee_devices[0].is_trusted());
    assert!(!upgraded.e2ee_devices[1].is_trusted());
    for (key, v) in [
        ("trusted_at", serde_json::Value::Null),
        ("revoked_at", "yesterday".into()),
        ("self_signature", "invalid".into()),
    ] {
        let mut invalid = value.clone();
        invalid["e2ee_devices"][0][key] = v;
        let loaded: CollabState = serde_json::from_value(invalid).unwrap();
        assert!(!loaded.e2ee_devices[0].is_trusted());
    }
}

#[test]
fn e2ee_pairing_between_separate_profiles() {
    use ion_of_notes::{client::Client, e2ee::*};
    let mut w = Workspace::default();
    w.settings.id = "pair".into();
    let mut c = Client::new(WorkspaceServer::new(w));
    let first = MemoryCredentialStore::default();
    let second = MemoryCredentialStore::default();
    let setup = initialize_e2ee_workspace(&mut c, "pair", "m-owner", &first).unwrap();
    let request = pairing_request(&second, "pair", "m-owner").unwrap();
    assert!(!request.contains("private"));
    assert!(!request.contains(&setup.content_key));
    let pending = approve_pairing(&mut c, &first, "pair", "m-owner", &request).unwrap();
    assert!(!pending.is_trusted());
    assert!(pending.key_envelope.is_none());
    assert_eq!(
        load_active_device_id(&second, "pair", "m-owner").unwrap(),
        Some(pending.device_id.clone())
    );
    assert!(unlock_e2ee_workspace_with_device(&mut c, "pair", "m-owner", &second).is_err());
    let (challenge, _) =
        start_device_verification(&mut c, "pair", "m-owner", &pending.device_id, &first).unwrap();
    ack_e2ee_verification(&mut c, "pair", "m-owner", &challenge.challenge_id, &second).unwrap();
    confirm_e2ee_verification(&mut c, "pair", "m-owner", &challenge.challenge_id, &first).unwrap();
    let opened = unlock_e2ee_workspace_with_device(&mut c, "pair", "m-owner", &second).unwrap();
    assert_eq!(opened.content_key, setup.content_key);
}
