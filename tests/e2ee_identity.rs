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
        hpke_open(&alice.private_hpke_key(), &envelope, b"ion-of-notes:aad").expect("hpke open");
    assert_eq!(opened, b"workspace root key bytes");
    assert!(alice.open_hpke(&envelope, b"ion-of-notes:aad").is_ok());
    assert!(bob.open_hpke(&envelope, b"ion-of-notes:aad").is_err());
    assert!(hpke_open(&alice.private_hpke_key(), &envelope, b"different aad").is_err());
    let mut tampered = envelope.clone();
    let mut bytes = BASE64.decode(&tampered.ciphertext).unwrap();
    bytes[0] ^= 1;
    tampered.ciphertext = BASE64.encode(bytes);
    assert!(hpke_open(&alice.private_hpke_key(), &tampered, b"ion-of-notes:aad").is_err());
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
