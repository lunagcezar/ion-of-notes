//! Generic encrypted envelope tests after legacy vault retirement (spec 0654).

use ion_of_notes::model::{CryptoError, EncryptedEnvelope};

#[test]
fn encrypted_envelope_roundtrip_hides_plaintext_and_rejects_tampering() {
    let envelope = EncryptedEnvelope::encrypt("correct horse battery", b"TOP SECRET", b"aad")
        .expect("encrypt");
    envelope.validate_structure().expect("valid envelope");
    assert!(
        !serde_json::to_string(&envelope)
            .unwrap()
            .contains("TOP SECRET")
    );
    assert_eq!(
        envelope.decrypt("correct horse battery", b"aad").unwrap(),
        b"TOP SECRET"
    );
    assert_eq!(
        envelope.decrypt("wrong", b"aad"),
        Err(CryptoError::Decryption)
    );
    assert_eq!(
        envelope.decrypt("correct horse battery", b"other"),
        Err(CryptoError::Decryption)
    );
    assert_eq!(
        EncryptedEnvelope::encrypt("", b"secret", b"aad"),
        Err(CryptoError::InvalidPassphrase)
    );
}
