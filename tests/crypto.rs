//! End-to-end encryption vault tests (spec 596).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use common::{data, v2_request};
use ion_of_notes::model::{
    CryptoError, EncryptedEnvelope, EncryptedVaultInput, Workspace, decrypt_page,
    decrypt_workspace, encrypt_page, encrypt_workspace,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

#[test]
fn encrypted_workspace_roundtrip_hides_plaintext_and_rejects_tampering() {
    let mut workspace = Workspace::seed("secret-vault");
    workspace.page_mut("p-home").unwrap().title = "TOP SECRET TITLE 7f3a".into();
    workspace.settings.id = "vault-workspace".into();

    let first = encrypt_workspace("correct horse battery", &workspace, "vault-workspace")
        .expect("encrypt workspace");
    first.validate_structure().expect("valid envelope");
    assert_eq!(first.version, 1);
    assert_eq!(first.kdf.algorithm, "argon2id");
    assert!(first.kdf.memory_kib >= 19_456);
    assert!(first.kdf.iterations >= 2);

    let serialized = serde_json::to_string(&first).unwrap();
    assert!(!serialized.contains("TOP SECRET TITLE 7f3a"));
    assert!(!serialized.contains("correct horse battery"));
    assert!(!serialized.contains("p-home"));

    let decrypted = decrypt_workspace("correct horse battery", &first, "vault-workspace")
        .expect("decrypt workspace");
    assert_eq!(decrypted, workspace);

    let second = encrypt_workspace("correct horse battery", &workspace, "vault-workspace")
        .expect("encrypt again");
    assert_ne!(first.nonce, second.nonce);
    assert_ne!(first.kdf.salt, second.kdf.salt);

    assert_eq!(
        decrypt_workspace("wrong passphrase", &first, "vault-workspace"),
        Err(CryptoError::Decryption)
    );
    assert_eq!(
        decrypt_workspace("correct horse battery", &first, "another-workspace"),
        Err(CryptoError::Decryption)
    );

    let mut raw = BASE64.decode(&first.ciphertext).unwrap();
    raw[0] ^= 0x40;
    let tampered = EncryptedEnvelope {
        ciphertext: BASE64.encode(raw),
        ..first.clone()
    };
    assert_eq!(
        decrypt_workspace("correct horse battery", &tampered, "vault-workspace"),
        Err(CryptoError::Decryption)
    );

    let mut bad_kdf = first.clone();
    bad_kdf.kdf.memory_kib = u32::MAX;
    assert!(matches!(
        bad_kdf.validate_structure(),
        Err(CryptoError::InvalidParameters(_))
    ));
    let mut bad_nonce = first.clone();
    bad_nonce.nonce = BASE64.encode([0u8; 4]);
    assert!(matches!(
        bad_nonce.validate_structure(),
        Err(CryptoError::InvalidEnvelope(_))
    ));
    assert_eq!(
        EncryptedEnvelope::encrypt("", b"secret", b"aad"),
        Err(CryptoError::InvalidPassphrase)
    );
}

#[test]
fn encrypted_page_is_bound_to_its_workspace_and_page_id() {
    let workspace = Workspace::seed("pages");
    let page = workspace.page("p-home").unwrap().clone();
    let envelope = encrypt_page("page passphrase", &page, "workspace-a").expect("encrypt page");
    let decrypted =
        decrypt_page("page passphrase", &envelope, "workspace-a", "p-home").expect("decrypt page");
    assert_eq!(decrypted, page);
    assert_eq!(
        decrypt_page("page passphrase", &envelope, "workspace-b", "p-home"),
        Err(CryptoError::Decryption)
    );
    assert_eq!(
        decrypt_page("page passphrase", &envelope, "workspace-a", "other-page"),
        Err(CryptoError::Decryption)
    );
}

#[test]
fn server_vault_api_stores_only_opaque_ciphertext_and_metadata() {
    let mut workspace = Workspace::seed("vault server");
    workspace.settings.id = "vault-server".into();
    workspace.page_mut("p-home").unwrap().title = "PRIVATE SERVER TITLE".into();
    let envelope =
        encrypt_workspace("server cannot read this", &workspace, "vault-server").expect("encrypt");
    let mut server = WorkspaceServer::new(workspace.clone());

    let missing = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/vault", None));
    assert_eq!(missing.status, 404);

    let input = EncryptedVaultInput {
        envelope: envelope.clone(),
    };
    let response = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/vault",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(!response.body.contains("PRIVATE SERVER TITLE"));
    let stored: ion_of_notes::model::EncryptedVault = data(&response);
    assert_eq!(stored.envelope, envelope);
    assert_eq!(stored.updated_by, "m-owner");
    assert!(!stored.updated_at.is_empty());

    let fetched = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/vault", None));
    assert_eq!(fetched.status, 200);
    let fetched: ion_of_notes::model::EncryptedVault = data(&fetched);
    assert_eq!(fetched.envelope, envelope);

    let workspace_response = server.handle(&v2_request(Method::Get, "/api/v2/workspace", None));
    assert_eq!(workspace_response.status, 200);
    assert!(!workspace_response.body.contains("ciphertext"));

    let decrypted = decrypt_workspace("server cannot read this", &fetched.envelope, "vault-server")
        .expect("client decrypts");
    assert_eq!(
        decrypted.page("p-home").unwrap().title,
        "PRIVATE SERVER TITLE"
    );

    let invalid = serde_json::json!({
        "envelope": {
            "version": 1,
            "kdf": envelope.kdf,
            "nonce": "%%%not-base64%%%",
            "ciphertext": envelope.ciphertext
        }
    });
    let rejected = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/vault",
        Some(invalid.to_string()),
    ));
    assert_eq!(rejected.status, 400);

    let deleted = server.handle(&v2_request(Method::Delete, "/api/v2/e2ee/vault", None));
    assert_eq!(deleted.status, 200);
    let after = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/vault", None));
    assert_eq!(after.status, 404);
}
