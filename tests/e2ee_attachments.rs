//! Encrypted attachment chunk/media tests (spec 607).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ion_of_notes::e2ee::EncryptedLocalStore;
use ion_of_notes::model::{
    AttachmentMetadata, EncryptedAttachment, decrypt_attachment, derive_attachment_key,
    derive_page_key, encrypt_attachment, generate_content_key,
};

fn attachment_key() -> String {
    let workspace_key = generate_content_key().unwrap();
    let page_key = derive_page_key(&workspace_key, "ws-files", "p-home").unwrap();
    derive_attachment_key(&page_key, "ws-files", "file-1").unwrap()
}

#[test]
fn chunked_attachment_roundtrips_and_detects_tampering() {
    let key = attachment_key();
    let metadata = AttachmentMetadata {
        filename: "SECRET-NAME.txt".into(),
        content_type: "text/plain".into(),
    };
    let aad = b"ion-of-notes:attachment-aad";
    let plaintext: Vec<u8> = (0..(150 * 1024 + 17))
        .map(|index| (index % 251) as u8)
        .collect();
    let encrypted = encrypt_attachment(&key, &metadata, &plaintext, aad).unwrap();
    assert_eq!(encrypted.version, 1);
    assert!(encrypted.chunks.len() >= 3);
    let serialized = serde_json::to_string(&encrypted).unwrap();
    assert!(!serialized.contains("SECRET-NAME.txt"));
    assert!(!serialized.contains("text/plain"));
    let (opened_metadata, opened_bytes) =
        decrypt_attachment(&key, &encrypted, aad).expect("decrypt attachment");
    assert_eq!(opened_metadata, metadata);
    assert_eq!(opened_bytes, plaintext);

    let empty = encrypt_attachment(&key, &metadata, b"", aad).unwrap();
    assert!(empty.chunks.is_empty());
    let (_, empty_bytes) = decrypt_attachment(&key, &empty, aad).unwrap();
    assert!(empty_bytes.is_empty());

    let single = encrypt_attachment(&key, &metadata, b"small file", aad).unwrap();
    assert_eq!(single.chunks.len(), 1);
    assert_eq!(
        decrypt_attachment(&key, &single, aad).unwrap().1,
        b"small file"
    );

    let wrong_key = derive_attachment_key(
        &derive_page_key(&generate_content_key().unwrap(), "ws-files", "p-home").unwrap(),
        "ws-files",
        "file-1",
    )
    .unwrap();
    assert!(decrypt_attachment(&wrong_key, &single, aad).is_err());
    assert!(decrypt_attachment(&key, &single, b"other aad").is_err());

    let mut tampered_metadata = encrypted.clone();
    let mut raw = BASE64
        .decode(&tampered_metadata.metadata.ciphertext)
        .unwrap();
    raw[0] ^= 0x20;
    tampered_metadata.metadata.ciphertext = BASE64.encode(raw);
    assert!(decrypt_attachment(&key, &tampered_metadata, aad).is_err());

    let mut tampered_chunk = encrypted.clone();
    let mut raw = BASE64.decode(&tampered_chunk.chunks[1]).unwrap();
    raw[0] ^= 0x40;
    tampered_chunk.chunks[1] = BASE64.encode(raw);
    assert!(decrypt_attachment(&key, &tampered_chunk, aad).is_err());

    let mut reordered = encrypted.clone();
    reordered.chunks.swap(0, 1);
    assert!(decrypt_attachment(&key, &reordered, aad).is_err());

    let mut truncated = encrypted.clone();
    truncated.chunks.pop();
    assert!(decrypt_attachment(&key, &truncated, aad).is_err());
    truncated.chunks = encrypted.chunks.clone();
    truncated.version = 2;
    assert!(decrypt_attachment(&key, &truncated, aad).is_err());

    let mut invalid = encrypted.clone();
    invalid.chunk_bytes = 0;
    assert!(invalid.validate_structure().is_err());
    invalid = encrypted.clone();
    invalid.nonce_prefix = BASE64.encode([0u8; 3]);
    assert!(invalid.validate_structure().is_err());
    invalid = encrypted.clone();
    invalid.chunks[0] = "not-base64".into();
    assert!(invalid.validate_structure().is_err());
    let _ = EncryptedAttachment {
        version: 1,
        chunk_bytes: 64 * 1024,
        nonce_prefix: encrypted.nonce_prefix.clone(),
        metadata: encrypted.metadata.clone(),
        chunks: encrypted.chunks.clone(),
    };
}

#[test]
fn local_attachment_cache_stores_only_ciphertext() {
    let root = common::temp_dir("e2ee-attachment-cache");
    let store = EncryptedLocalStore::new(&root).unwrap();
    let key = attachment_key();
    let metadata = AttachmentMetadata {
        filename: "LOCAL-SECRET.pdf".into(),
        content_type: "application/pdf".into(),
    };
    let encrypted = encrypt_attachment(&key, &metadata, b"LOCAL-PLAINTEXT-BYTES", b"aad").unwrap();
    store
        .save_attachment("ws-files", "file-1", 2, &encrypted)
        .expect("save attachment");
    let mut contents = String::new();
    fn read_all(path: &std::path::Path, out: &mut String) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                read_all(&entry.path(), out);
            } else {
                out.push_str(&std::fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    read_all(&root, &mut contents);
    assert!(!contents.contains("LOCAL-SECRET.pdf"));
    assert!(!contents.contains("LOCAL-PLAINTEXT-BYTES"));
    let stored = store
        .load_attachment("ws-files", "file-1")
        .unwrap()
        .expect("stored attachment");
    assert_eq!(stored.revision, 2);
    assert_eq!(stored.encrypted, encrypted);
    assert!(store.load_attachment("other-ws", "file-1").is_err());
    assert!(
        store
            .load_attachment("ws-files", "missing")
            .unwrap()
            .is_none()
    );
    store.delete_attachment("ws-files", "file-1").unwrap();
    assert!(
        store
            .load_attachment("ws-files", "file-1")
            .unwrap()
            .is_none()
    );
    let _ = std::fs::remove_dir_all(root);
}
