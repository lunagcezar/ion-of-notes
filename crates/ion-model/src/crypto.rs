//! Client-side authenticated encryption for opaque workspace vaults
//! (spec 596).
//!
//! The envelope stores only public KDF parameters, a random salt, a random
//! nonce and base64 ciphertext/tag. Passphrases never leave the caller.

use std::fmt;

use aes_gcm::aead::array::Array;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::page::Page;
use super::workspace::Workspace;

/// Current encrypted-envelope format version.
pub const ENVELOPE_VERSION: u8 = 1;
/// Argon2id memory cost in KiB used for new envelopes.
pub const DEFAULT_KDF_MEMORY_KIB: u32 = 19_456;
/// Argon2id iterations used for new envelopes.
pub const DEFAULT_KDF_ITERATIONS: u32 = 2;
/// Argon2id parallelism used for new envelopes.
pub const DEFAULT_KDF_PARALLELISM: u32 = 1;
const SALT_BYTES: usize = 16;
const NONCE_BYTES: usize = 12;
const KEY_BYTES: usize = 32;
const MAX_CIPHERTEXT_BYTES: usize = 64 * 1024 * 1024;
const MAX_KDF_MEMORY_KIB: u32 = 262_144;
const MAX_KDF_ITERATIONS: u32 = 16;
const MAX_KDF_PARALLELISM: u32 = 16;

/// Cryptographic or envelope validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    InvalidPassphrase,
    InvalidParameters(String),
    InvalidEnvelope(String),
    Rng,
    KeyDerivation,
    Encryption,
    Decryption,
    Serialization(String),
    Deserialization(String),
    InvalidKey(String),
    SignatureInvalid,
    Hpke(String),
    Mls(String),
    Sync(String),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CryptoError::InvalidPassphrase => {
                write!(formatter, "passphrase must not be empty")
            }
            CryptoError::InvalidParameters(message) => {
                write!(formatter, "invalid encryption parameters: {message}")
            }
            CryptoError::InvalidEnvelope(message) => {
                write!(formatter, "invalid encrypted envelope: {message}")
            }
            CryptoError::Rng => write!(formatter, "could not read secure random bytes"),
            CryptoError::KeyDerivation => write!(formatter, "could not derive encryption key"),
            CryptoError::Encryption => write!(formatter, "could not encrypt payload"),
            CryptoError::Decryption => {
                write!(
                    formatter,
                    "could not decrypt payload (wrong key or tampered data)"
                )
            }
            CryptoError::Serialization(message) => {
                write!(formatter, "could not serialize vault payload: {message}")
            }
            CryptoError::Deserialization(message) => {
                write!(formatter, "could not deserialize vault payload: {message}")
            }
            CryptoError::InvalidKey(message) => {
                write!(formatter, "invalid key material: {message}")
            }
            CryptoError::SignatureInvalid => {
                write!(formatter, "signature verification failed")
            }
            CryptoError::Hpke(message) => {
                write!(formatter, "HPKE envelope failed: {message}")
            }
            CryptoError::Mls(message) => {
                write!(formatter, "MLS operation failed: {message}")
            }
            CryptoError::Sync(message) => {
                write!(formatter, "E2EE sync verification failed: {message}")
            }
        }
    }
}

impl std::error::Error for CryptoError {}

/// Public Argon2id parameters and salt (never secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub algorithm: String,
    pub salt: String,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    fn new() -> Result<Self, CryptoError> {
        let mut salt = [0u8; SALT_BYTES];
        getrandom::fill(&mut salt).map_err(|_| CryptoError::Rng)?;
        Ok(Self {
            algorithm: "argon2id".to_string(),
            salt: BASE64.encode(salt),
            memory_kib: DEFAULT_KDF_MEMORY_KIB,
            iterations: DEFAULT_KDF_ITERATIONS,
            parallelism: DEFAULT_KDF_PARALLELISM,
        })
    }

    fn validate(&self) -> Result<Vec<u8>, CryptoError> {
        if !self.algorithm.eq_ignore_ascii_case("argon2id") {
            return Err(CryptoError::InvalidParameters(format!(
                "unsupported KDF `{}`",
                self.algorithm
            )));
        }
        if self.memory_kib < 8 * self.parallelism || self.memory_kib > MAX_KDF_MEMORY_KIB {
            return Err(CryptoError::InvalidParameters(
                "memory_kib is outside the supported range".to_string(),
            ));
        }
        if self.iterations == 0 || self.iterations > MAX_KDF_ITERATIONS {
            return Err(CryptoError::InvalidParameters(
                "iterations is outside the supported range".to_string(),
            ));
        }
        if self.parallelism == 0 || self.parallelism > MAX_KDF_PARALLELISM {
            return Err(CryptoError::InvalidParameters(
                "parallelism is outside the supported range".to_string(),
            ));
        }
        let salt = BASE64
            .decode(&self.salt)
            .map_err(|_| CryptoError::InvalidEnvelope("salt is not base64".to_string()))?;
        if salt.len() != SALT_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "salt has the wrong length".to_string(),
            ));
        }
        Ok(salt)
    }

    fn derive_key(&self, passphrase: &str) -> Result<[u8; KEY_BYTES], CryptoError> {
        if passphrase.is_empty() {
            return Err(CryptoError::InvalidPassphrase);
        }
        let salt = self.validate()?;
        let params = Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(KEY_BYTES),
        )
        .map_err(|error| CryptoError::InvalidParameters(error.to_string()))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut key = [0u8; KEY_BYTES];
        argon
            .hash_password_into(passphrase.as_bytes(), &salt, &mut key)
            .map_err(|_| CryptoError::KeyDerivation)?;
        Ok(key)
    }
}

/// Opaque authenticated-encryption envelope safe to store on an untrusted
/// server. It contains no plaintext and no encryption key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    pub version: u8,
    pub kdf: KdfParams,
    pub nonce: String,
    pub ciphertext: String,
}

impl EncryptedEnvelope {
    /// Encrypt arbitrary bytes with a passphrase-derived AES-256-GCM key.
    /// `associated_data` is authenticated but not stored (for example a
    /// workspace id/context string).
    pub fn encrypt(
        passphrase: &str,
        plaintext: &[u8],
        associated_data: &[u8],
    ) -> Result<Self, CryptoError> {
        if passphrase.is_empty() {
            return Err(CryptoError::InvalidPassphrase);
        }
        let kdf = KdfParams::new()?;
        let key = kdf.derive_key(passphrase)?;
        let mut nonce_bytes = [0u8; NONCE_BYTES];
        getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::Rng)?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
        let nonce = Array(nonce_bytes);
        let payload = Payload {
            msg: plaintext,
            aad: associated_data,
        };
        let ciphertext = cipher
            .encrypt(&nonce, payload)
            .map_err(|_| CryptoError::Encryption)?;
        if ciphertext.len() > MAX_CIPHERTEXT_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "ciphertext exceeds the supported size".to_string(),
            ));
        }
        Ok(Self {
            version: ENVELOPE_VERSION,
            kdf,
            nonce: BASE64.encode(nonce_bytes),
            ciphertext: BASE64.encode(ciphertext),
        })
    }

    /// Validate structure and decrypt the authenticated ciphertext.
    pub fn decrypt(
        &self,
        passphrase: &str,
        associated_data: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        self.validate_structure()?;
        let key = self.kdf.derive_key(passphrase)?;
        let nonce_bytes = BASE64
            .decode(&self.nonce)
            .map_err(|_| CryptoError::InvalidEnvelope("nonce is not base64".to_string()))?;
        let ciphertext = BASE64
            .decode(&self.ciphertext)
            .map_err(|_| CryptoError::InvalidEnvelope("ciphertext is not base64".to_string()))?;
        if ciphertext.len() > MAX_CIPHERTEXT_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "ciphertext exceeds the supported size".to_string(),
            ));
        }
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
        let nonce_array: [u8; NONCE_BYTES] = nonce_bytes
            .try_into()
            .map_err(|_| CryptoError::InvalidEnvelope("nonce has the wrong length".to_string()))?;
        let nonce = Nonce::from(nonce_array);
        let payload = Payload {
            msg: &ciphertext,
            aad: associated_data,
        };
        cipher
            .decrypt(&nonce, payload)
            .map_err(|_| CryptoError::Decryption)
    }

    /// Validate version, KDF limits, nonce length and ciphertext encoding
    /// without requiring the passphrase.
    pub fn validate_structure(&self) -> Result<(), CryptoError> {
        if self.version != ENVELOPE_VERSION {
            return Err(CryptoError::InvalidEnvelope(format!(
                "unsupported envelope version {}",
                self.version
            )));
        }
        self.kdf.validate()?;
        let nonce = BASE64
            .decode(&self.nonce)
            .map_err(|_| CryptoError::InvalidEnvelope("nonce is not base64".to_string()))?;
        if nonce.len() != NONCE_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "nonce has the wrong length".to_string(),
            ));
        }
        let ciphertext = BASE64
            .decode(&self.ciphertext)
            .map_err(|_| CryptoError::InvalidEnvelope("ciphertext is not base64".to_string()))?;
        if ciphertext.len() < 16 || ciphertext.len() > MAX_CIPHERTEXT_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "ciphertext has an invalid length".to_string(),
            ));
        }
        Ok(())
    }

    /// Serialize and encrypt any JSON value.
    pub fn encrypt_json<T: Serialize>(
        passphrase: &str,
        value: &T,
        associated_data: &[u8],
    ) -> Result<Self, CryptoError> {
        let bytes = serde_json::to_vec(value)
            .map_err(|error| CryptoError::Serialization(error.to_string()))?;
        Self::encrypt(passphrase, &bytes, associated_data)
    }

    /// Decrypt and deserialize a JSON value.
    pub fn decrypt_json<T: DeserializeOwned>(
        &self,
        passphrase: &str,
        associated_data: &[u8],
    ) -> Result<T, CryptoError> {
        let bytes = self.decrypt(passphrase, associated_data)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| CryptoError::Deserialization(error.to_string()))
    }
}

/// Stored server-side metadata around an opaque envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedVault {
    pub envelope: EncryptedEnvelope,
    pub updated_at: String,
    pub updated_by: String,
}

/// Client upload body for an opaque encrypted vault. The server validates
/// only the envelope structure and stores the bytes without the passphrase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedVaultInput {
    pub envelope: EncryptedEnvelope,
}

/// Associated data binding a workspace envelope to its workspace id.
pub fn workspace_associated_data(workspace_id: &str) -> Vec<u8> {
    format!("ion-of-notes:workspace-vault:v{ENVELOPE_VERSION}:{workspace_id}").into_bytes()
}

/// Encrypt a complete workspace snapshot for an untrusted server.
pub fn encrypt_workspace(
    passphrase: &str,
    workspace: &Workspace,
    workspace_id: &str,
) -> Result<EncryptedEnvelope, CryptoError> {
    EncryptedEnvelope::encrypt_json(
        passphrase,
        workspace,
        &workspace_associated_data(workspace_id),
    )
}

/// Decrypt a complete workspace snapshot encrypted by [`encrypt_workspace`].
pub fn decrypt_workspace(
    passphrase: &str,
    envelope: &EncryptedEnvelope,
    workspace_id: &str,
) -> Result<Workspace, CryptoError> {
    envelope.decrypt_json(passphrase, &workspace_associated_data(workspace_id))
}

/// Encrypt one page payload for an untrusted server.
pub fn encrypt_page(
    passphrase: &str,
    page: &Page,
    workspace_id: &str,
) -> Result<EncryptedEnvelope, CryptoError> {
    let aad = format!(
        "ion-of-notes:page-vault:v{ENVELOPE_VERSION}:{workspace_id}:{}",
        page.id
    );
    EncryptedEnvelope::encrypt_json(passphrase, page, aad.as_bytes())
}

/// Decrypt one page payload encrypted by [`encrypt_page`].
pub fn decrypt_page(
    passphrase: &str,
    envelope: &EncryptedEnvelope,
    workspace_id: &str,
    page_id: &str,
) -> Result<Page, CryptoError> {
    let aad = format!("ion-of-notes:page-vault:v{ENVELOPE_VERSION}:{workspace_id}:{page_id}");
    envelope.decrypt_json(passphrase, aad.as_bytes())
}
