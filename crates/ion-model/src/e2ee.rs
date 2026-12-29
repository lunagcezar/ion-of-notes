//! E2EE identity, ML S credentials, HPKE envelopes and recovery helpers
//! (spec 605, ADR-029).

mod checkpoint;
mod managed;
pub use managed::{validate_mls_commit, validate_mls_welcome};

use std::collections::BTreeMap;
use std::fmt;

use aes_gcm::aead::array::Array;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use hpke::{
    Deserializable, OpModeR, OpModeS, Serializable,
    aead::AesGcm256,
    kdf::HkdfSha256,
    kem::{Kem, X25519HkdfSha256},
    single_shot_open, single_shot_seal,
};
use openmls::framing::ProcessedMessageContent;
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::{signatures::Signer as _, types::SignatureScheme};
use serde::{Deserialize, Serialize};

use super::crypto::{CryptoError, EncryptedEnvelope};
use super::now_iso;
use super::page::{Page, SearchResult};
use super::settings::WorkspaceContentMode;
use super::workspace::Workspace;

const HPKE_VERSION: u8 = 1;
const HPKE_INFO: &[u8] = b"ion-of-notes:e2ee:hpke:v1";
const HPKE_KEM_NAME: &str = "DHKEM(X25519, HKDF-SHA256)";
const HPKE_KDF_NAME: &str = "HKDF-SHA256";
const HPKE_AEAD_NAME: &str = "AES-256-GCM";
const SIGNATURE_BYTES: usize = 64;
const KEY_BYTES: usize = 32;
const RECOVERY_KEY_BYTES: usize = 32;
const MAX_DEVICE_LABEL_LEN: usize = 120;
const MAX_DEVICE_ID_LEN: usize = 128;

/// Public device record stored by the server. It contains no private key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub workspace_id: String,
    pub member_id: String,
    pub device_id: String,
    pub label: String,
    pub signing_key: String,
    pub hpke_key: String,
    pub created_at: String,
    pub self_signature: String,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub approval_signature: Option<String>,
    #[serde(default)]
    pub revoked_at: Option<String>,
    #[serde(default)]
    pub revoked_by: Option<String>,
    #[serde(default)]
    pub revocation_signature: Option<String>,
    /// Content key sealed to this device's HPKE public key (spec 615).
    #[serde(default)]
    pub key_envelope: Option<HpkeEnvelope>,
    /// When the device was marked trusted by a code-confirmed verification
    /// (spec 616). The first device of a member is trusted at enrollment.
    #[serde(default)]
    pub trusted_at: Option<String>,
    /// Trusted device that confirmed this device, or `self` for the first one.
    #[serde(default)]
    pub trusted_by: Option<String>,
}

impl DeviceRecord {
    /// A device can unwrap sealed workspace keys only while trusted and active.
    pub fn is_trusted(&self) -> bool {
        self.trusted_at.is_some() && self.revoked_at.is_none()
    }
}

/// Client request to enroll a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceEnrollmentInput {
    pub device_id: String,
    pub label: String,
    pub signing_key: String,
    pub hpke_key: String,
    pub self_signature: String,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub approval_signature: Option<String>,
    /// Content key sealed to this device's HPKE public key (spec 615).
    #[serde(default)]
    pub key_envelope: Option<HpkeEnvelope>,
}

/// Preflight impact of revoking one device on shared MLS pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevocationImpact {
    pub device_id: String,
    pub affected_pages: usize,
    pub auto_updatable_pages: usize,
    pub pages_losing_last_administrator: Vec<String>,
}

/// Signed revocation request for another active device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevocationInput {
    pub signed_by: String,
    pub signature: String,
}

/// Pending code-confirmed verification between two devices (spec 616).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceVerificationChallenge {
    pub challenge_id: String,
    pub workspace_id: String,
    pub member_id: String,
    pub initiator_device_id: String,
    pub target_device_id: String,
    /// Short comparison code encrypted to the target device's HPKE key.
    pub code_envelope: HpkeEnvelope,
    pub created_at: String,
    #[serde(default)]
    pub target_confirmed_at: Option<String>,
    #[serde(default)]
    pub initiator_confirmed_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
}

/// Signed request to start verifying a pending device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceVerificationCreateInput {
    pub challenge_id: String,
    pub initiator_device_id: String,
    pub target_device_id: String,
    pub code_envelope: HpkeEnvelope,
    pub signature: String,
}

/// Signed acknowledgement or final confirmation of a device challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceVerificationConfirmInput {
    pub device_id: String,
    pub signature: String,
}

/// Optional delivery is part of the initiator's signed final confirmation.
#[derive(Serialize, Deserialize)]
pub struct DeviceConfirmation {
    #[serde(flatten)]
    pub confirmation: DeviceVerificationConfirmInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_envelope: Option<HpkeEnvelope>,
}

impl DeviceConfirmation {
    pub fn payload(&self, challenge: &DeviceVerificationChallenge) -> Result<Vec<u8>, CryptoError> {
        let mut payload = device_verification_confirm_payload(
            &challenge.workspace_id,
            &challenge.member_id,
            &challenge.challenge_id,
            &challenge.initiator_device_id,
            &challenge.target_device_id,
        );
        if let Some(envelope) = &self.key_envelope {
            envelope.validate_structure()?;
            payload.extend_from_slice(b"\ndevice-envelope:v1\n");
            serde_json::to_writer(&mut payload, envelope)
                .map_err(|e| CryptoError::Serialization(e.to_string()))?;
        }
        Ok(payload)
    }
    pub fn verify(
        &self,
        challenge: &DeviceVerificationChallenge,
        initiator: &DeviceRecord,
    ) -> Result<(), CryptoError> {
        if !initiator.is_trusted()
            || initiator.workspace_id != challenge.workspace_id
            || initiator.member_id != challenge.member_id
            || initiator.device_id != challenge.initiator_device_id
            || self.confirmation.device_id != initiator.device_id
        {
            return Err(CryptoError::SignatureInvalid);
        }
        DeviceIdentity::verify_signature(
            &initiator.signing_key,
            &self.payload(challenge)?,
            &self.confirmation.signature,
        )
    }
}

/// Result of a completed verification challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceVerificationComplete {
    pub challenge: DeviceVerificationChallenge,
    pub device: DeviceRecord,
}

/// Stored metadata around an opaque recovery-key envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedRecoveryRecord {
    pub envelope: EncryptedEnvelope,
    pub updated_at: String,
    pub updated_by: String,
}

/// Client upload body for an opaque recovery record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedRecoveryInput {
    pub envelope: EncryptedEnvelope,
}

/// Public-key HPKE envelope produced by [`hpke_seal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HpkeEnvelope {
    pub version: u8,
    pub kem: String,
    pub kdf: String,
    pub aead: String,
    pub encapsulated_key: String,
    pub ciphertext: String,
}

impl HpkeEnvelope {
    /// Validate the suite identifiers and base64 component bounds.
    pub fn validate_structure(&self) -> Result<(), CryptoError> {
        if self.version != HPKE_VERSION
            || self.kem != HPKE_KEM_NAME
            || self.kdf != HPKE_KDF_NAME
            || self.aead != HPKE_AEAD_NAME
        {
            return Err(CryptoError::Hpke(
                "unsupported HPKE suite/version".to_string(),
            ));
        }
        let encapsulated = BASE64
            .decode(&self.encapsulated_key)
            .map_err(|_| CryptoError::Hpke("encapsulated key is not base64".to_string()))?;
        if encapsulated.len() != KEY_BYTES {
            return Err(CryptoError::Hpke(
                "encapsulated key has the wrong length".to_string(),
            ));
        }
        let ciphertext = BASE64
            .decode(&self.ciphertext)
            .map_err(|_| CryptoError::Hpke("ciphertext is not base64".to_string()))?;
        if ciphertext.len() < 16 || ciphertext.len() > 4096 {
            return Err(CryptoError::Hpke(
                "ciphertext has an invalid length".to_string(),
            ));
        }
        Ok(())
    }
}

/// Device identity with private MLS signature key and HPKE private key.
/// Serialize only into the OS credential store, never into workspace state.
#[derive(Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub workspace_id: String,
    pub member_id: String,
    pub device_id: String,
    pub label: String,
    signing_key: SignatureKeyPair,
    hpke_private_key: String,
    hpke_public_key: String,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DeviceIdentity")
            .field("workspace_id", &self.workspace_id)
            .field("member_id", &self.member_id)
            .field("device_id", &self.device_id)
            .field("label", &self.label)
            .field("signing_key", &"<redacted>")
            .field("hpke_private_key", &"<redacted>")
            .field("hpke_public_key", &self.hpke_public_key)
            .finish()
    }
}

impl DeviceIdentity {
    /// Generate a fresh Ed25519 signing key and X25519 HPKE key pair.
    pub fn generate(
        workspace_id: &str,
        member_id: &str,
        device_id: &str,
        label: &str,
    ) -> Result<Self, CryptoError> {
        validate_device_fields(workspace_id, member_id, device_id, label)?;
        let signing_key = SignatureKeyPair::new(SignatureScheme::ED25519).map_err(|error| {
            CryptoError::InvalidKey(format!("signing key generation: {error:?}"))
        })?;
        let (hpke_private, hpke_public) = <X25519HkdfSha256 as Kem>::gen_keypair();
        Ok(Self {
            workspace_id: workspace_id.to_string(),
            member_id: member_id.to_string(),
            device_id: device_id.to_string(),
            label: label.to_string(),
            signing_key,
            hpke_private_key: BASE64.encode(hpke_private.to_bytes()),
            hpke_public_key: BASE64.encode(hpke_public.to_bytes()),
        })
    }

    /// Base64 Ed25519 public key used in the MLS basic credential/device record.
    pub fn signing_public_key(&self) -> Result<String, CryptoError> {
        Ok(BASE64.encode(self.signing_key.to_public_vec()))
    }

    /// Base64 X25519 HPKE public key.
    pub fn hpke_public_key(&self) -> &str {
        &self.hpke_public_key
    }

    /// Base64 HPKE private key (only for credential-store persistence).
    pub fn private_hpke_key(&self) -> &str {
        &self.hpke_private_key
    }

    /// Sign an arbitrary byte string with the device Ed25519 key.
    pub fn sign(&self, payload: &[u8]) -> Result<String, CryptoError> {
        let signature = self
            .signing_key
            .sign(payload)
            .map_err(|_| CryptoError::SignatureInvalid)?;
        Ok(BASE64.encode(signature))
    }

    /// Verify an Ed25519 signature against a base64 public key.
    pub fn verify_signature(
        public_key: &str,
        payload: &[u8],
        signature: &str,
    ) -> Result<(), CryptoError> {
        let public_key = decode_exact(public_key, KEY_BYTES, "signing key")?;
        let signature = decode_exact(signature, SIGNATURE_BYTES, "signature")?;
        let provider = OpenMlsRustCrypto::default();
        provider
            .crypto()
            .verify_signature(SignatureScheme::ED25519, payload, &public_key, &signature)
            .map_err(|_| CryptoError::SignatureInvalid)
    }

    /// Build the signed enrollment request, optionally approved by an existing
    /// trusted device of the same member.
    pub fn enrollment(
        &self,
        approver: Option<&DeviceIdentity>,
    ) -> Result<DeviceEnrollmentInput, CryptoError> {
        let signing_key = self.signing_public_key()?;
        let self_signature = self.sign(&device_binding_payload(
            &self.workspace_id,
            &self.member_id,
            &self.device_id,
            &signing_key,
            &self.hpke_public_key,
        ))?;
        let (approved_by, approval_signature) = if let Some(approver) = approver {
            if approver.workspace_id != self.workspace_id
                || approver.member_id != self.member_id
                || approver.device_id == self.device_id
            {
                return Err(CryptoError::InvalidParameters(
                    "approver must be another active device of the same member".to_string(),
                ));
            }
            let signature = approver.sign(&device_approval_payload(
                &self.workspace_id,
                &self.member_id,
                &approver.device_id,
                &self.device_id,
                &signing_key,
                &self.hpke_public_key,
            ))?;
            (Some(approver.device_id.clone()), Some(signature))
        } else {
            (None, None)
        };
        Ok(DeviceEnrollmentInput {
            device_id: self.device_id.clone(),
            label: self.label.clone(),
            signing_key,
            hpke_key: self.hpke_public_key.clone(),
            self_signature,
            approved_by,
            approval_signature,
            key_envelope: None,
        })
    }

    /// Build the OpenMLS basic credential bound to this device's signing key.
    pub fn mls_credential(&self) -> Result<openmls::prelude::CredentialWithKey, CryptoError> {
        let credential = BasicCredential::new(credential_bytes(&self.member_id, &self.device_id));
        Ok(CredentialWithKey {
            credential: credential.into(),
            signature_key: self.signing_key.to_public_vec().into(),
        })
    }

    /// Open an HPKE envelope addressed to this device.
    pub fn open_hpke(
        &self,
        envelope: &HpkeEnvelope,
        associated_data: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        hpke_open(&self.hpke_private_key, envelope, associated_data)
    }

    /// Seal the workspace content key to this device's HPKE public key.
    pub fn seal_content_key(&self, content_key: &str) -> Result<HpkeEnvelope, CryptoError> {
        derive_page_key(content_key, &self.workspace_id, "__validation__")?;
        hpke_seal(
            &self.hpke_public_key,
            content_key.as_bytes(),
            &device_content_key_aad(&self.workspace_id, &self.member_id, &self.device_id),
        )
    }

    /// Open and validate the workspace content key sealed to this device.
    pub fn open_content_key(&self, envelope: &HpkeEnvelope) -> Result<String, CryptoError> {
        let bytes = self.open_hpke(
            envelope,
            &device_content_key_aad(&self.workspace_id, &self.member_id, &self.device_id),
        )?;
        let content_key = String::from_utf8(bytes)
            .map_err(|_| CryptoError::InvalidKey("content key is not UTF-8".to_string()))?;
        derive_page_key(&content_key, &self.workspace_id, "__validation__")?;
        Ok(content_key)
    }

    /// Build a signed enrollment that also carries the sealed content key.
    pub fn enrollment_with_content_key(
        &self,
        approver: Option<&DeviceIdentity>,
        content_key: &str,
    ) -> Result<DeviceEnrollmentInput, CryptoError> {
        let mut enrollment = self.enrollment(approver)?;
        enrollment.key_envelope = Some(self.seal_content_key(content_key)?);
        Ok(enrollment)
    }
}

fn validate_device_fields(
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
    label: &str,
) -> Result<(), CryptoError> {
    if workspace_id.trim().is_empty() || workspace_id.len() > MAX_DEVICE_ID_LEN {
        return Err(CryptoError::InvalidParameters(
            "workspace id is invalid".to_string(),
        ));
    }
    if member_id.trim().is_empty() || member_id.len() > MAX_DEVICE_ID_LEN {
        return Err(CryptoError::InvalidParameters(
            "member id is invalid".to_string(),
        ));
    }
    if device_id.trim().is_empty()
        || device_id.len() > MAX_DEVICE_ID_LEN
        || device_id.contains('/')
        || device_id.contains('\0')
    {
        return Err(CryptoError::InvalidParameters(
            "device id is invalid".to_string(),
        ));
    }
    if label.trim().is_empty() || label.len() > MAX_DEVICE_LABEL_LEN || label.contains('\0') {
        return Err(CryptoError::InvalidParameters(
            "device label is invalid".to_string(),
        ));
    }
    Ok(())
}

fn decode_exact(value: &str, length: usize, name: &str) -> Result<Vec<u8>, CryptoError> {
    let bytes = BASE64
        .decode(value)
        .map_err(|_| CryptoError::InvalidKey(format!("{name} is not base64")))?;
    if bytes.len() != length {
        return Err(CryptoError::InvalidKey(format!(
            "{name} must be {length} bytes"
        )));
    }
    Ok(bytes)
}

/// Canonical bytes signed by a device for its own public keys.
pub fn device_binding_payload(
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
    signing_key: &str,
    hpke_key: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:device-self:v1\n{workspace_id}\n{member_id}\n{device_id}\n{signing_key}\n{hpke_key}"
    )
    .into_bytes()
}

/// Canonical bytes signed by an existing trusted device approving a new one.
pub fn device_approval_payload(
    workspace_id: &str,
    member_id: &str,
    approver_device_id: &str,
    device_id: &str,
    signing_key: &str,
    hpke_key: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:device-approval:v1\n{workspace_id}\n{member_id}\n{approver_device_id}\n{device_id}\n{signing_key}\n{hpke_key}"
    )
    .into_bytes()
}

/// Canonical bytes signed by an active device revoking another device.
pub fn device_revocation_payload(
    workspace_id: &str,
    member_id: &str,
    target_device_id: &str,
    signed_by_device_id: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:device-revocation:v1\n{workspace_id}\n{member_id}\n{target_device_id}\n{signed_by_device_id}"
    )
    .into_bytes()
}

/// Generate a random six-digit comparison code (leading zeroes preserved).
pub fn generate_device_verification_code() -> Result<String, CryptoError> {
    loop {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes).map_err(|_| CryptoError::Rng)?;
        let value = u32::from_be_bytes(bytes);
        if value < 4_294_000_000 {
            return Ok(format!("{:06}", value % 1_000_000));
        }
    }
}

fn validate_verification_code(code: &str) -> Result<(), CryptoError> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CryptoError::InvalidParameters(
            "verification code must be six digits".to_string(),
        ));
    }
    Ok(())
}

fn validate_challenge_id(challenge_id: &str) -> Result<(), CryptoError> {
    if challenge_id.is_empty()
        || challenge_id.len() > MAX_DEVICE_ID_LEN
        || !challenge_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(CryptoError::InvalidParameters(
            "verification challenge id is invalid".to_string(),
        ));
    }
    Ok(())
}

/// Canonical AAD binding a verification code envelope to one challenge.
pub fn device_verification_code_aad(
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    initiator_device_id: &str,
    target_device_id: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:verification-code:v1\n{workspace_id}\n{member_id}\n{challenge_id}\n{initiator_device_id}\n{target_device_id}"
    )
    .into_bytes()
}

/// Seal a comparison code to the target device's X25519 HPKE key.
pub fn seal_device_verification_code(
    target_hpke_key: &str,
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    initiator_device_id: &str,
    target_device_id: &str,
    code: &str,
) -> Result<HpkeEnvelope, CryptoError> {
    validate_challenge_id(challenge_id)?;
    validate_verification_code(code)?;
    let payload = serde_json::json!({
        "challenge_id": challenge_id,
        "code": code,
    });
    let plaintext = serde_json::to_vec(&payload)
        .map_err(|error| CryptoError::Serialization(error.to_string()))?;
    hpke_seal(
        target_hpke_key,
        &plaintext,
        &device_verification_code_aad(
            workspace_id,
            member_id,
            challenge_id,
            initiator_device_id,
            target_device_id,
        ),
    )
}

/// Open the comparison code for a challenge addressed to this device.
pub fn open_device_verification_code(
    target: &DeviceIdentity,
    workspace_id: &str,
    member_id: &str,
    challenge: &DeviceVerificationChallenge,
) -> Result<String, CryptoError> {
    if target.workspace_id != workspace_id
        || target.member_id != member_id
        || challenge.workspace_id != workspace_id
        || challenge.member_id != member_id
        || challenge.target_device_id != target.device_id
    {
        return Err(CryptoError::InvalidParameters(
            "verification challenge is not addressed to this device".to_string(),
        ));
    }
    let plaintext = target.open_hpke(
        &challenge.code_envelope,
        &device_verification_code_aad(
            workspace_id,
            member_id,
            &challenge.challenge_id,
            &challenge.initiator_device_id,
            &challenge.target_device_id,
        ),
    )?;
    let payload: serde_json::Value = serde_json::from_slice(&plaintext)
        .map_err(|error| CryptoError::Deserialization(error.to_string()))?;
    if payload.get("challenge_id").and_then(|value| value.as_str())
        != Some(challenge.challenge_id.as_str())
    {
        return Err(CryptoError::Deserialization(
            "verification code challenge mismatch".to_string(),
        ));
    }
    let code = payload
        .get("code")
        .and_then(|value| value.as_str())
        .ok_or_else(|| CryptoError::Deserialization("verification code is missing".to_string()))?;
    validate_verification_code(code)?;
    Ok(code.to_string())
}

fn verification_envelope_transcript(envelope: &HpkeEnvelope) -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        envelope.version,
        envelope.kem,
        envelope.kdf,
        envelope.aead,
        envelope.encapsulated_key,
        envelope.ciphertext
    )
}

/// Canonical bytes signed by a trusted device starting a challenge.
pub fn device_verification_create_payload(
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    initiator_device_id: &str,
    target_device_id: &str,
    envelope: &HpkeEnvelope,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:verification-create:v1\n{workspace_id}\n{member_id}\n{challenge_id}\n{initiator_device_id}\n{target_device_id}\n{}",
        verification_envelope_transcript(envelope)
    )
    .into_bytes()
}

/// Canonical bytes signed by the target device acknowledging the challenge.
pub fn device_verification_ack_payload(
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    initiator_device_id: &str,
    target_device_id: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:verification-ack:v1\n{workspace_id}\n{member_id}\n{challenge_id}\n{initiator_device_id}\n{target_device_id}"
    )
    .into_bytes()
}

/// Canonical bytes signed by the trusted initiator confirming the challenge.
pub fn device_verification_confirm_payload(
    workspace_id: &str,
    member_id: &str,
    challenge_id: &str,
    initiator_device_id: &str,
    target_device_id: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:verification-confirm:v1\n{workspace_id}\n{member_id}\n{challenge_id}\n{initiator_device_id}\n{target_device_id}"
    )
    .into_bytes()
}

/// Verify the signed challenge creation request against a trusted initiator.
pub fn verify_device_verification_create(
    input: &DeviceVerificationCreateInput,
    workspace_id: &str,
    member_id: &str,
    initiator: &DeviceRecord,
) -> Result<(), CryptoError> {
    validate_challenge_id(&input.challenge_id)?;
    if initiator.workspace_id != workspace_id
        || initiator.member_id != member_id
        || initiator.device_id != input.initiator_device_id
    {
        return Err(CryptoError::SignatureInvalid);
    }
    let payload = device_verification_create_payload(
        workspace_id,
        member_id,
        &input.challenge_id,
        &input.initiator_device_id,
        &input.target_device_id,
        &input.code_envelope,
    );
    DeviceIdentity::verify_signature(&initiator.signing_key, &payload, &input.signature)
}

/// Verify the target device's acknowledgement signature.
pub fn verify_device_verification_ack(
    input: &DeviceVerificationConfirmInput,
    workspace_id: &str,
    member_id: &str,
    challenge: &DeviceVerificationChallenge,
    target: &DeviceRecord,
) -> Result<(), CryptoError> {
    if target.workspace_id != workspace_id
        || target.member_id != member_id
        || target.device_id != challenge.target_device_id
        || input.device_id != challenge.target_device_id
    {
        return Err(CryptoError::SignatureInvalid);
    }
    let payload = device_verification_ack_payload(
        workspace_id,
        member_id,
        &challenge.challenge_id,
        &challenge.initiator_device_id,
        &challenge.target_device_id,
    );
    DeviceIdentity::verify_signature(&target.signing_key, &payload, &input.signature)
}

/// Verify the trusted initiator's final challenge confirmation signature.
pub fn verify_device_verification_confirm(
    input: &DeviceVerificationConfirmInput,
    workspace_id: &str,
    member_id: &str,
    challenge: &DeviceVerificationChallenge,
    initiator: &DeviceRecord,
) -> Result<(), CryptoError> {
    if initiator.workspace_id != workspace_id
        || initiator.member_id != member_id
        || initiator.device_id != challenge.initiator_device_id
        || input.device_id != challenge.initiator_device_id
    {
        return Err(CryptoError::SignatureInvalid);
    }
    let payload = device_verification_confirm_payload(
        workspace_id,
        member_id,
        &challenge.challenge_id,
        &challenge.initiator_device_id,
        &challenge.target_device_id,
    );
    DeviceIdentity::verify_signature(&initiator.signing_key, &payload, &input.signature)
}

/// Canonical AAD binding a sealed content-key envelope to one device.
pub fn device_content_key_aad(workspace_id: &str, member_id: &str, device_id: &str) -> Vec<u8> {
    format!("ion-of-notes:e2ee:device-content-key:v1\n{workspace_id}\n{member_id}\n{device_id}")
        .into_bytes()
}

/// Verify keys, structure and self-signature of an enrollment request.
pub fn verify_device_self_enrollment(
    input: &DeviceEnrollmentInput,
    workspace_id: &str,
    member_id: &str,
) -> Result<(), CryptoError> {
    validate_device_fields(workspace_id, member_id, &input.device_id, &input.label)?;
    let signing_key = decode_exact(&input.signing_key, KEY_BYTES, "signing key")?;
    let hpke_key = decode_exact(&input.hpke_key, KEY_BYTES, "HPKE public key")?;
    let _ = (signing_key, hpke_key);
    if let Some(envelope) = &input.key_envelope {
        envelope.validate_structure()?;
    }
    let payload = device_binding_payload(
        workspace_id,
        member_id,
        &input.device_id,
        &input.signing_key,
        &input.hpke_key,
    );
    DeviceIdentity::verify_signature(&input.signing_key, &payload, &input.self_signature)
}

/// Verify that an existing active device approved a new device enrollment.
pub fn verify_device_approval(
    input: &DeviceEnrollmentInput,
    workspace_id: &str,
    member_id: &str,
    approver: &DeviceRecord,
) -> Result<(), CryptoError> {
    if approver.workspace_id != workspace_id
        || approver.member_id != member_id
        || approver.revoked_at.is_some()
    {
        return Err(CryptoError::SignatureInvalid);
    }
    if input.approved_by.as_deref() != Some(approver.device_id.as_str()) {
        return Err(CryptoError::SignatureInvalid);
    }
    let signature = input
        .approval_signature
        .as_deref()
        .ok_or(CryptoError::SignatureInvalid)?;
    let payload = device_approval_payload(
        workspace_id,
        member_id,
        &approver.device_id,
        &input.device_id,
        &input.signing_key,
        &input.hpke_key,
    );
    DeviceIdentity::verify_signature(&approver.signing_key, &payload, signature)
}

/// Verify a signed revocation of `target` by `signed_by`.
pub fn verify_device_revocation(
    workspace_id: &str,
    member_id: &str,
    target: &DeviceRecord,
    signed_by: &DeviceRecord,
    signature: &str,
) -> Result<(), CryptoError> {
    if target.workspace_id != workspace_id
        || target.member_id != member_id
        || signed_by.workspace_id != workspace_id
        || signed_by.member_id != member_id
        || signed_by.revoked_at.is_some()
        || signed_by.device_id == target.device_id
    {
        return Err(CryptoError::SignatureInvalid);
    }
    let payload = device_revocation_payload(
        workspace_id,
        member_id,
        &target.device_id,
        &signed_by.device_id,
    );
    DeviceIdentity::verify_signature(&signed_by.signing_key, &payload, signature)
}

/// Seal bytes to an X25519 HPKE public key (base64).
pub fn hpke_seal(
    recipient_public_key: &str,
    plaintext: &[u8],
    associated_data: &[u8],
) -> Result<HpkeEnvelope, CryptoError> {
    let public_bytes = decode_exact(recipient_public_key, KEY_BYTES, "HPKE public key")?;
    let public_key = <X25519HkdfSha256 as Kem>::PublicKey::from_bytes(&public_bytes)
        .map_err(|error| CryptoError::Hpke(format!("invalid public key: {error:?}")))?;
    let (encapped, ciphertext) = single_shot_seal::<AesGcm256, HkdfSha256, X25519HkdfSha256>(
        &OpModeS::Base,
        &public_key,
        HPKE_INFO,
        plaintext,
        associated_data,
    )
    .map_err(|error| CryptoError::Hpke(format!("seal: {error:?}")))?;
    Ok(HpkeEnvelope {
        version: HPKE_VERSION,
        kem: HPKE_KEM_NAME.to_string(),
        kdf: HPKE_KDF_NAME.to_string(),
        aead: HPKE_AEAD_NAME.to_string(),
        encapsulated_key: BASE64.encode(encapped.to_bytes()),
        ciphertext: BASE64.encode(ciphertext),
    })
}

/// Open an HPKE envelope with a recipient private key (base64).
pub fn hpke_open(
    recipient_private_key: &str,
    envelope: &HpkeEnvelope,
    associated_data: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    if envelope.version != HPKE_VERSION
        || envelope.kem != HPKE_KEM_NAME
        || envelope.kdf != HPKE_KDF_NAME
        || envelope.aead != HPKE_AEAD_NAME
    {
        return Err(CryptoError::Hpke(
            "unsupported HPKE suite/version".to_string(),
        ));
    }
    let private_bytes = decode_exact(recipient_private_key, KEY_BYTES, "HPKE private key")?;
    let private_key = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(&private_bytes)
        .map_err(|error| CryptoError::Hpke(format!("invalid private key: {error:?}")))?;
    let encapsulated = BASE64
        .decode(&envelope.encapsulated_key)
        .map_err(|_| CryptoError::Hpke("encapsulated key is not base64".to_string()))?;
    let encapsulated = <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(&encapsulated)
        .map_err(|error| CryptoError::Hpke(format!("invalid encapsulated key: {error:?}")))?;
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .map_err(|_| CryptoError::Hpke("ciphertext is not base64".to_string()))?;
    let plaintext = single_shot_open::<AesGcm256, HkdfSha256, X25519HkdfSha256>(
        &OpModeR::Base,
        &private_key,
        &encapsulated,
        HPKE_INFO,
        &ciphertext,
        associated_data,
    )
    .map_err(|error| CryptoError::Hpke(format!("open: {error:?}")))?;
    Ok(plaintext)
}

/// Generate a random high-entropy recovery key (base64).
pub fn generate_recovery_key() -> Result<String, CryptoError> {
    let mut bytes = [0u8; RECOVERY_KEY_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::Rng)?;
    Ok(BASE64.encode(bytes))
}

fn recovery_aad(workspace_id: &str, member_id: &str) -> Vec<u8> {
    format!("ion-of-notes:e2ee:recovery:v1\n{workspace_id}\n{member_id}").into_bytes()
}

/// Wrap arbitrary recovery material with the recovery key using the existing
/// Argon2id + AES-256-GCM envelope (AAD binds workspace and member).
pub fn encrypt_recovery_bundle(
    recovery_key: &str,
    workspace_id: &str,
    member_id: &str,
    payload: &[u8],
) -> Result<EncryptedEnvelope, CryptoError> {
    if recovery_key.len() < 40 {
        return Err(CryptoError::InvalidPassphrase);
    }
    EncryptedEnvelope::encrypt(
        recovery_key,
        payload,
        &recovery_aad(workspace_id, member_id),
    )
}

/// Decrypt a recovery bundle created by [`encrypt_recovery_bundle`].
pub fn decrypt_recovery_bundle(
    recovery_key: &str,
    envelope: &EncryptedEnvelope,
    workspace_id: &str,
    member_id: &str,
) -> Result<Vec<u8>, CryptoError> {
    envelope.decrypt(recovery_key, &recovery_aad(workspace_id, member_id))
}

/// Build a server-stored recovery record from a fresh envelope.
pub fn recovery_record(envelope: EncryptedEnvelope, updated_by: &str) -> EncryptedRecoveryRecord {
    EncryptedRecoveryRecord {
        envelope,
        updated_at: now_iso(),
        updated_by: updated_by.to_string(),
    }
}

const CONTENT_BLOB_VERSION: u8 = 1;
const CONTENT_NONCE_BYTES: usize = 12;

/// AES-256-GCM ciphertext with a fresh nonce; AAD is supplied by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedBlob {
    pub version: u8,
    pub nonce: String,
    pub ciphertext: String,
}

impl EncryptedBlob {
    /// Validate version, base64 nonce length and ciphertext size bounds.
    pub fn validate_structure(&self) -> Result<(), CryptoError> {
        if self.version != CONTENT_BLOB_VERSION {
            return Err(CryptoError::InvalidEnvelope(format!(
                "unsupported content blob version {}",
                self.version
            )));
        }
        let nonce = BASE64
            .decode(&self.nonce)
            .map_err(|_| CryptoError::InvalidEnvelope("nonce is not base64".to_string()))?;
        if nonce.len() != CONTENT_NONCE_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "nonce has the wrong length".to_string(),
            ));
        }
        let ciphertext = BASE64
            .decode(&self.ciphertext)
            .map_err(|_| CryptoError::InvalidEnvelope("ciphertext is not base64".to_string()))?;
        if ciphertext.len() < 16 || ciphertext.len() > 16 * 1024 * 1024 {
            return Err(CryptoError::InvalidEnvelope(
                "ciphertext has an invalid length".to_string(),
            ));
        }
        Ok(())
    }
}

/// Server-side metadata record for one client-encrypted page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedE2eePage {
    pub page_id: String,
    pub blob: EncryptedBlob,
    pub revision: u64,
    pub updated_at: String,
    pub updated_by: String,
}

/// Client update body for an encrypted page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedE2eePageInput {
    pub blob: EncryptedBlob,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Workspace E2EE mode switch request/response shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eeModeInput {
    pub mode: WorkspaceContentMode,
}

/// Generate a random workspace content key (base64 32 bytes).
pub fn generate_content_key() -> Result<String, CryptoError> {
    let mut key = [0u8; KEY_BYTES];
    getrandom::fill(&mut key).map_err(|_| CryptoError::Rng)?;
    let output = BASE64.encode(key);
    key.fill(0);
    Ok(output)
}

/// Derive a per-page key from the workspace content key with HKDF-SHA256.
pub fn derive_page_key(
    workspace_key: &str,
    workspace_id: &str,
    page_id: &str,
) -> Result<String, CryptoError> {
    let ikm = decode_exact(workspace_key, KEY_BYTES, "workspace content key")?;
    let provider = OpenMlsRustCrypto::default();
    let prk = provider
        .crypto()
        .hkdf_extract(
            openmls_traits::types::HashType::Sha2_256,
            b"ion-of-notes:e2ee:page-key:v1",
            &ikm,
        )
        .map_err(|_| CryptoError::KeyDerivation)?;
    let info = format!("{workspace_id}\0{page_id}");
    let okm = provider
        .crypto()
        .hkdf_expand(
            openmls_traits::types::HashType::Sha2_256,
            prk.as_slice(),
            info.as_bytes(),
            KEY_BYTES,
        )
        .map_err(|_| CryptoError::KeyDerivation)?;
    Ok(BASE64.encode(okm.as_slice()))
}

/// Seal bytes with a base64 32-byte content key using AES-256-GCM.
pub fn seal_with_content_key(
    content_key: &str,
    plaintext: &[u8],
    associated_data: &[u8],
) -> Result<EncryptedBlob, CryptoError> {
    let key = decode_exact(content_key, KEY_BYTES, "content key")?;
    let mut nonce_bytes = [0u8; CONTENT_NONCE_BYTES];
    getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::Rng)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
    let ciphertext = cipher
        .encrypt(
            &Array(nonce_bytes),
            Payload {
                msg: plaintext,
                aad: associated_data,
            },
        )
        .map_err(|_| CryptoError::Encryption)?;
    Ok(EncryptedBlob {
        version: CONTENT_BLOB_VERSION,
        nonce: BASE64.encode(nonce_bytes),
        ciphertext: BASE64.encode(ciphertext),
    })
}

/// Open an [`EncryptedBlob`] with a base64 32-byte content key.
pub fn open_with_content_key(
    content_key: &str,
    blob: &EncryptedBlob,
    associated_data: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    blob.validate_structure()?;
    let key = decode_exact(content_key, KEY_BYTES, "content key")?;
    let nonce = BASE64
        .decode(&blob.nonce)
        .map_err(|_| CryptoError::InvalidEnvelope("nonce is not base64".to_string()))?;
    let nonce: [u8; CONTENT_NONCE_BYTES] = nonce
        .try_into()
        .map_err(|_| CryptoError::InvalidEnvelope("nonce has the wrong length".to_string()))?;
    let ciphertext = BASE64
        .decode(&blob.ciphertext)
        .map_err(|_| CryptoError::InvalidEnvelope("ciphertext is not base64".to_string()))?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
    cipher
        .decrypt(
            &Nonce::from(nonce),
            Payload {
                msg: &ciphertext,
                aad: associated_data,
            },
        )
        .map_err(|_| CryptoError::Decryption)
}

/// AAD for a page content blob, binding workspace and page identity.
pub fn page_content_associated_data(workspace_id: &str, page_id: &str) -> Vec<u8> {
    format!("ion-of-notes:e2ee:page-content:v1\0{workspace_id}\0{page_id}").into_bytes()
}

/// Encrypt a complete page payload with its derived page key.
pub fn encrypt_page_content(
    page: &Page,
    page_key: &str,
    workspace_id: &str,
) -> Result<EncryptedBlob, CryptoError> {
    let plaintext =
        serde_json::to_vec(page).map_err(|error| CryptoError::Serialization(error.to_string()))?;
    seal_with_content_key(
        page_key,
        &plaintext,
        &page_content_associated_data(workspace_id, &page.id),
    )
}

/// Decrypt a page blob and verify it belongs to the requested workspace/page.
pub fn decrypt_page_content(
    blob: &EncryptedBlob,
    page_key: &str,
    workspace_id: &str,
    page_id: &str,
) -> Result<Page, CryptoError> {
    let plaintext = open_with_content_key(
        page_key,
        blob,
        &page_content_associated_data(workspace_id, page_id),
    )?;
    let page: Page = serde_json::from_slice(&plaintext)
        .map_err(|error| CryptoError::Deserialization(error.to_string()))?;
    if page.id != page_id {
        return Err(CryptoError::InvalidEnvelope(
            "decrypted page id does not match its envelope".to_string(),
        ));
    }
    Ok(page)
}

const ATTACHMENT_VERSION: u8 = 1;
/// Default encrypted attachment chunk size before AEAD overhead.
pub const ATTACHMENT_CHUNK_BYTES: u32 = 64 * 1024;
const MAX_ATTACHMENT_CHUNK_BYTES: u32 = 1024 * 1024;
const MAX_ATTACHMENT_CHUNKS: usize = 100_000;
const ATTACHMENT_NONCE_PREFIX_BYTES: usize = 8;
const MAX_ATTACHMENT_FILENAME_LEN: usize = 512;
const MAX_ATTACHMENT_CONTENT_TYPE_LEN: usize = 255;

/// Client-side metadata encrypted inside an attachment package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMetadata {
    pub filename: String,
    pub content_type: String,
}

/// Versioned chunked encrypted attachment. The server stores this shape
/// without being able to read metadata or bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedAttachment {
    pub version: u8,
    pub chunk_bytes: u32,
    pub nonce_prefix: String,
    pub metadata: EncryptedBlob,
    pub chunks: Vec<String>,
}

impl EncryptedAttachment {
    /// Validate structural limits without keys or plaintext.
    pub fn validate_structure(&self) -> Result<(), CryptoError> {
        if self.version != ATTACHMENT_VERSION {
            return Err(CryptoError::InvalidEnvelope(format!(
                "unsupported attachment version {}",
                self.version
            )));
        }
        if self.chunk_bytes == 0 || self.chunk_bytes > MAX_ATTACHMENT_CHUNK_BYTES {
            return Err(CryptoError::InvalidParameters(
                "attachment chunk size is outside the supported range".to_string(),
            ));
        }
        if self.chunks.len() > MAX_ATTACHMENT_CHUNKS {
            return Err(CryptoError::InvalidParameters(
                "attachment has too many chunks".to_string(),
            ));
        }
        let prefix = BASE64
            .decode(&self.nonce_prefix)
            .map_err(|_| CryptoError::InvalidEnvelope("nonce_prefix is not base64".to_string()))?;
        if prefix.len() != ATTACHMENT_NONCE_PREFIX_BYTES {
            return Err(CryptoError::InvalidEnvelope(
                "nonce_prefix has the wrong length".to_string(),
            ));
        }
        self.metadata.validate_structure()?;
        let max_ciphertext = usize::try_from(self.chunk_bytes)
            .unwrap_or(usize::MAX)
            .saturating_add(16);
        for chunk in &self.chunks {
            let bytes = BASE64.decode(chunk).map_err(|_| {
                CryptoError::InvalidEnvelope("attachment chunk is not base64".to_string())
            })?;
            if bytes.len() < 16 || bytes.len() > max_ciphertext {
                return Err(CryptoError::InvalidEnvelope(
                    "attachment chunk has an invalid length".to_string(),
                ));
            }
        }
        Ok(())
    }
}

/// Server-side opaque attachment record with revision metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedAttachmentRecord {
    pub attachment_id: String,
    #[serde(default)]
    pub page_id: Option<String>,
    pub encrypted: EncryptedAttachment,
    pub revision: u64,
    pub updated_at: String,
    pub updated_by: String,
}

/// Client upload/update body for an encrypted attachment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedAttachmentInput {
    #[serde(default)]
    pub page_id: Option<String>,
    pub encrypted: EncryptedAttachment,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Derive an attachment key from the page key with HKDF-SHA256.
pub fn derive_attachment_key(
    page_key: &str,
    workspace_id: &str,
    attachment_id: &str,
) -> Result<String, CryptoError> {
    let ikm = decode_exact(page_key, KEY_BYTES, "page key")?;
    let provider = OpenMlsRustCrypto::default();
    let prk = provider
        .crypto()
        .hkdf_extract(
            openmls_traits::types::HashType::Sha2_256,
            b"ion-of-notes:e2ee:attachment-key:v1",
            &ikm,
        )
        .map_err(|_| CryptoError::KeyDerivation)?;
    let info = format!("{workspace_id}\0{attachment_id}");
    let okm = provider
        .crypto()
        .hkdf_expand(
            openmls_traits::types::HashType::Sha2_256,
            prk.as_slice(),
            info.as_bytes(),
            KEY_BYTES,
        )
        .map_err(|_| CryptoError::KeyDerivation)?;
    Ok(BASE64.encode(okm.as_slice()))
}

fn attachment_metadata_aad(associated_data: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(associated_data.len() + 9);
    aad.extend_from_slice(associated_data);
    aad.extend_from_slice(b"\0metadata");
    aad
}

fn attachment_chunk_aad(associated_data: &[u8], index: usize, count: usize) -> Vec<u8> {
    let mut aad = Vec::with_capacity(associated_data.len() + 32);
    aad.extend_from_slice(associated_data);
    aad.extend_from_slice(format!("\0chunk\0{index}\0{count}").as_bytes());
    aad
}

fn attachment_nonce(
    prefix: &[u8; ATTACHMENT_NONCE_PREFIX_BYTES],
    index: usize,
) -> [u8; CONTENT_NONCE_BYTES] {
    let mut nonce = [0u8; CONTENT_NONCE_BYTES];
    nonce[..ATTACHMENT_NONCE_PREFIX_BYTES].copy_from_slice(prefix);
    let index = u32::try_from(index).unwrap_or(u32::MAX).to_be_bytes();
    nonce[ATTACHMENT_NONCE_PREFIX_BYTES..].copy_from_slice(&index);
    nonce
}

/// Encrypt attachment metadata and bytes into independently authenticated chunks.
pub fn encrypt_attachment(
    attachment_key: &str,
    metadata: &AttachmentMetadata,
    plaintext: &[u8],
    associated_data: &[u8],
) -> Result<EncryptedAttachment, CryptoError> {
    let key = decode_exact(attachment_key, KEY_BYTES, "attachment key")?;
    if metadata.filename.is_empty()
        || metadata.filename.len() > MAX_ATTACHMENT_FILENAME_LEN
        || metadata.filename.contains('\0')
    {
        return Err(CryptoError::InvalidParameters(
            "attachment filename is invalid".to_string(),
        ));
    }
    if metadata.content_type.len() > MAX_ATTACHMENT_CONTENT_TYPE_LEN
        || metadata.content_type.contains('\0')
    {
        return Err(CryptoError::InvalidParameters(
            "attachment content type is invalid".to_string(),
        ));
    }
    let chunk_bytes = ATTACHMENT_CHUNK_BYTES as usize;
    let chunk_count = if plaintext.is_empty() {
        0
    } else {
        plaintext.len().div_ceil(chunk_bytes)
    };
    if chunk_count > MAX_ATTACHMENT_CHUNKS {
        return Err(CryptoError::InvalidParameters(
            "attachment exceeds the chunk limit".to_string(),
        ));
    }
    let metadata_json = serde_json::to_vec(metadata)
        .map_err(|error| CryptoError::Serialization(error.to_string()))?;
    let metadata_blob = seal_with_content_key(
        attachment_key,
        &metadata_json,
        &attachment_metadata_aad(associated_data),
    )?;
    let mut prefix = [0u8; ATTACHMENT_NONCE_PREFIX_BYTES];
    getrandom::fill(&mut prefix).map_err(|_| CryptoError::Rng)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
    let mut chunks = Vec::with_capacity(chunk_count);
    for (index, chunk) in plaintext.chunks(chunk_bytes).enumerate() {
        let nonce = attachment_nonce(&prefix, index);
        let aad = attachment_chunk_aad(associated_data, index, chunk_count);
        let ciphertext = cipher
            .encrypt(
                &Array(nonce),
                Payload {
                    msg: chunk,
                    aad: &aad,
                },
            )
            .map_err(|_| CryptoError::Encryption)?;
        chunks.push(BASE64.encode(ciphertext));
    }
    Ok(EncryptedAttachment {
        version: ATTACHMENT_VERSION,
        chunk_bytes: ATTACHMENT_CHUNK_BYTES,
        nonce_prefix: BASE64.encode(prefix),
        metadata: metadata_blob,
        chunks,
    })
}

/// Decrypt and validate an encrypted attachment package.
pub fn decrypt_attachment(
    attachment_key: &str,
    encrypted: &EncryptedAttachment,
    associated_data: &[u8],
) -> Result<(AttachmentMetadata, Vec<u8>), CryptoError> {
    encrypted.validate_structure()?;
    let key = decode_exact(attachment_key, KEY_BYTES, "attachment key")?;
    let metadata_json = open_with_content_key(
        attachment_key,
        &encrypted.metadata,
        &attachment_metadata_aad(associated_data),
    )?;
    let metadata: AttachmentMetadata = serde_json::from_slice(&metadata_json)
        .map_err(|error| CryptoError::Deserialization(error.to_string()))?;
    let prefix_vec = BASE64
        .decode(&encrypted.nonce_prefix)
        .map_err(|_| CryptoError::InvalidEnvelope("nonce_prefix is not base64".to_string()))?;
    let prefix: [u8; ATTACHMENT_NONCE_PREFIX_BYTES] = prefix_vec.try_into().map_err(|_| {
        CryptoError::InvalidEnvelope("nonce_prefix has the wrong length".to_string())
    })?;
    let chunk_count = encrypted.chunks.len();
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::KeyDerivation)?;
    let mut plaintext = Vec::new();
    for (index, chunk) in encrypted.chunks.iter().enumerate() {
        let ciphertext = BASE64.decode(chunk).map_err(|_| {
            CryptoError::InvalidEnvelope("attachment chunk is not base64".to_string())
        })?;
        let nonce = attachment_nonce(&prefix, index);
        let aad = attachment_chunk_aad(associated_data, index, chunk_count);
        let decrypted = cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| CryptoError::Decryption)?;
        if decrypted.len() > encrypted.chunk_bytes as usize {
            return Err(CryptoError::InvalidEnvelope(
                "decrypted attachment chunk exceeds chunk_bytes".to_string(),
            ));
        }
        plaintext.extend_from_slice(&decrypted);
    }
    Ok((metadata, plaintext))
}

const MLS_CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

fn credential_bytes(member_id: &str, device_id: &str) -> Vec<u8> {
    format!("{member_id}:{device_id}").into_bytes()
}

fn mls_group_config() -> MlsGroupCreateConfig {
    MlsGroupCreateConfig::builder()
        .ciphersuite(MLS_CIPHERSUITE)
        .wire_format_policy(openmls::group::PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .build()
}

/// Validate the package's enrolled recipient and return the OpenMLS package reference.
pub fn validate_mls_key_package(device: &DeviceRecord, wire: &str) -> Result<String, CryptoError> {
    let provider = OpenMlsRustCrypto::default();
    let package = parse_key_package(&provider, wire)?;
    let leaf = package.leaf_node();
    if !device.is_trusted()
        || leaf.credential().serialized_content()
            != credential_bytes(&device.member_id, &device.device_id)
        || BASE64.encode(leaf.signature_key().as_slice()) != device.signing_key
    {
        return Err(CryptoError::SignatureInvalid);
    }
    package
        .hash_ref(provider.crypto())
        .map(|reference| BASE64.encode(reference.as_slice()))
        .map_err(|_| CryptoError::Mls("could not calculate the KeyPackage reference".into()))
}

fn parse_key_package(provider: &OpenMlsRustCrypto, wire: &str) -> Result<KeyPackage, CryptoError> {
    let bytes = BASE64
        .decode(wire)
        .map_err(|_| CryptoError::InvalidKey("key package is not base64".to_string()))?;
    let incoming = KeyPackageIn::tls_deserialize_exact(&bytes)
        .map_err(|error| CryptoError::Mls(format!("parse key package: {error:?}")))?;
    let package = incoming
        .validate(
            provider.crypto(),
            openmls::versions::ProtocolVersion::default(),
        )
        .map_err(|error| CryptoError::Mls(format!("validate key package: {error:?}")))?;
    if package.ciphersuite() != MLS_CIPHERSUITE {
        return Err(CryptoError::Mls(
            "unsupported KeyPackage ciphersuite".into(),
        ));
    }
    Ok(package)
}

/// Result of adding a device to a page MLS group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsGroupWelcome {
    pub commit: String,
    pub welcome: String,
}

/// Decrypted outcome of an MLS page message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MlsProcessed {
    Application(Vec<u8>),
    Commit,
}

/// Local lifecycle of one page's MLS group on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MlsGroupLifecycle {
    /// No local group state exists for the page.
    Absent,
    /// Group state exists and accepts application messages.
    Active,
    /// The device was removed from the group; a new Welcome may replace it.
    Removed,
}

/// Client-side MLS device with OpenMLS provider state and page groups.
pub struct MlsDevice {
    identity: DeviceIdentity,
    provider: OpenMlsRustCrypto,
    groups: BTreeMap<String, MlsGroup>,
}

impl MlsDevice {
    pub fn new(identity: DeviceIdentity) -> Self {
        Self {
            identity,
            provider: OpenMlsRustCrypto::default(),
            groups: BTreeMap::new(),
        }
    }

    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    /// Generate a one-time OpenMLS KeyPackage (base64 TLS bytes).
    pub fn generate_key_package(&self) -> Result<String, CryptoError> {
        let credential = self.identity.mls_credential()?;
        let bundle = KeyPackage::builder()
            .build(
                MLS_CIPHERSUITE,
                &self.provider,
                &self.identity.signing_key,
                credential,
            )
            .map_err(|error| CryptoError::Mls(format!("generate key package: {error:?}")))?;
        let bytes = bundle
            .key_package()
            .tls_serialize_detached()
            .map_err(|error| CryptoError::Mls(format!("serialize key package: {error:?}")))?;
        Ok(BASE64.encode(bytes))
    }

    fn page_group_id(
        provider: &OpenMlsRustCrypto,
        workspace_id: &str,
        page_id: &str,
    ) -> Result<GroupId, CryptoError> {
        let bytes = provider
            .crypto()
            .hash(
                openmls_traits::types::HashType::Sha2_256,
                format!("ion-of-notes:e2ee:page-group:v1\0{workspace_id}\0{page_id}").as_bytes(),
            )
            .map_err(|_| CryptoError::KeyDerivation)?;
        Ok(GroupId::from_slice(&bytes))
    }

    /// Create a one-member MLS page group for a page in this device workspace.
    pub fn create_page_group(
        &mut self,
        workspace_id: &str,
        page_id: &str,
    ) -> Result<(), CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        if self.groups.contains_key(page_id) {
            return Err(CryptoError::Mls(format!(
                "page group {page_id} already exists"
            )));
        }
        let group_id = Self::page_group_id(&self.provider, workspace_id, page_id)?;
        let credential = self.identity.mls_credential()?;
        let group = MlsGroup::new_with_group_id(
            &self.provider,
            &self.identity.signing_key,
            &mls_group_config(),
            group_id,
            credential,
        )
        .map_err(|error| CryptoError::Mls(format!("create group: {error:?}")))?;
        self.groups.insert(page_id.to_string(), group);
        Ok(())
    }

    /// Add a device from its base64 KeyPackage; returns commit and welcome.
    pub fn add_device_to_page(
        &mut self,
        workspace_id: &str,
        page_id: &str,
        key_package: &str,
    ) -> Result<MlsGroupWelcome, CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        let key_package = parse_key_package(&self.provider, key_package)?;
        let Self {
            identity,
            provider,
            groups,
        } = self;
        let group = groups
            .get_mut(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let (commit, welcome, _) = group
            .add_members(provider, &identity.signing_key, &[key_package])
            .map_err(|error| CryptoError::Mls(format!("add member: {error:?}")))?;
        group
            .merge_pending_commit(provider)
            .map_err(|error| CryptoError::Mls(format!("merge add commit: {error:?}")))?;
        Ok(MlsGroupWelcome {
            commit: BASE64.encode(
                commit
                    .tls_serialize_detached()
                    .map_err(|error| CryptoError::Mls(format!("serialize commit: {error:?}")))?,
            ),
            welcome: BASE64.encode(
                welcome
                    .tls_serialize_detached()
                    .map_err(|error| CryptoError::Mls(format!("serialize welcome: {error:?}")))?,
            ),
        })
    }

    /// Join a page group using the Welcome produced by an add commit.
    pub fn join_page_group(
        &mut self,
        workspace_id: &str,
        page_id: &str,
        welcome: &MlsGroupWelcome,
    ) -> Result<(), CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        let expected_group_id = Self::page_group_id(&self.provider, workspace_id, page_id)?;
        let bytes = BASE64
            .decode(&welcome.welcome)
            .map_err(|_| CryptoError::InvalidKey("welcome is not base64".to_string()))?;
        let message = MlsMessageIn::tls_deserialize_exact(&bytes)
            .map_err(|error| CryptoError::Mls(format!("parse welcome: {error:?}")))?;
        let welcome = match message.extract() {
            MlsMessageBodyIn::Welcome(welcome) => welcome,
            _ => {
                return Err(CryptoError::Mls(
                    "message is not an MLS Welcome".to_string(),
                ));
            }
        };
        let config = mls_group_config();
        // A removed device keeps its old group checkpoint until a new Welcome
        // is fully staged. OpenMLS validates the Welcome first and only then
        // replaces the stored group with the same id (re-admission lifecycle).
        let staged =
            StagedWelcome::build_from_welcome(&self.provider, config.join_config(), welcome)
                .map_err(|error| CryptoError::Mls(format!("stage welcome: {error:?}")))?
                .replace_old_group()
                .build()
                .map_err(|error| CryptoError::Mls(format!("stage welcome: {error:?}")))?;
        let group = staged
            .into_group(&self.provider)
            .map_err(|error| CryptoError::Mls(format!("join group: {error:?}")))?;
        if group.group_id().as_slice() != expected_group_id.as_slice() {
            return Err(CryptoError::Mls(
                "welcome belongs to a different page group".to_string(),
            ));
        }
        self.groups.insert(page_id.to_string(), group);
        Ok(())
    }

    /// Remove a device by member id and device id; returns the commit message.
    pub fn remove_member_from_page(
        &mut self,
        workspace_id: &str,
        page_id: &str,
        member_id: &str,
        device_id: &str,
    ) -> Result<String, CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        let Self {
            identity,
            provider,
            groups,
        } = self;
        let group = groups
            .get_mut(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let credential = credential_bytes(member_id, device_id);
        let leaf_index = group
            .members()
            .find(|member| member.credential.serialized_content() == credential.as_slice())
            .map(|member| member.index)
            .ok_or_else(|| {
                CryptoError::Mls("device is not a member of this page group".to_string())
            })?;
        let (commit, _, _) = group
            .remove_members(provider, &identity.signing_key, &[leaf_index])
            .map_err(|error| CryptoError::Mls(format!("remove member: {error:?}")))?;
        group
            .merge_pending_commit(provider)
            .map_err(|error| CryptoError::Mls(format!("merge remove commit: {error:?}")))?;
        Ok(BASE64.encode(
            commit
                .tls_serialize_detached()
                .map_err(|error| CryptoError::Mls(format!("serialize remove commit: {error:?}")))?,
        ))
    }

    /// Encrypt an application message in a page group (base64 MLS wire bytes).
    pub fn encrypt_page_message(
        &mut self,
        page_id: &str,
        plaintext: &[u8],
    ) -> Result<String, CryptoError> {
        let Self {
            identity,
            provider,
            groups,
        } = self;
        let group = groups
            .get_mut(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let message = group
            .create_message(provider, &identity.signing_key, plaintext)
            .map_err(|error| CryptoError::Mls(format!("create message: {error:?}")))?;
        Ok(BASE64.encode(
            message
                .tls_serialize_detached()
                .map_err(|error| CryptoError::Mls(format!("serialize message: {error:?}")))?,
        ))
    }

    /// Process a page group commit or application message.
    pub fn process_page_message(
        &mut self,
        workspace_id: &str,
        page_id: &str,
        message: &str,
    ) -> Result<MlsProcessed, CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        let bytes = BASE64
            .decode(message)
            .map_err(|_| CryptoError::InvalidKey("MLS message is not base64".to_string()))?;
        let incoming = MlsMessageIn::tls_deserialize_exact(&bytes)
            .map_err(|error| CryptoError::Mls(format!("parse message: {error:?}")))?;
        let protocol = incoming
            .try_into_protocol_message()
            .map_err(|_| CryptoError::Mls("message is not an MLS protocol message".to_string()))?;
        let Self {
            provider, groups, ..
        } = self;
        let group = groups
            .get_mut(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let processed = group
            .process_message(provider, protocol)
            .map_err(|error| CryptoError::Mls(format!("process message: {error:?}")))?;
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(message) => {
                Ok(MlsProcessed::Application(message.into_bytes()))
            }
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                group
                    .merge_staged_commit(provider, *staged)
                    .map_err(|error| CryptoError::Mls(format!("merge commit: {error:?}")))?;
                Ok(MlsProcessed::Commit)
            }
            ProcessedMessageContent::ProposalMessage(_) => Err(CryptoError::Mls(
                "standalone proposals are not supported by this sync path".to_string(),
            )),
            _ => Err(CryptoError::Mls(
                "unsupported MLS message content".to_string(),
            )),
        }
    }

    /// Decrypt an application message; fails for commits or non-members.
    pub fn decrypt_page_message(
        &mut self,
        workspace_id: &str,
        page_id: &str,
        message: &str,
    ) -> Result<Vec<u8>, CryptoError> {
        match self.process_page_message(workspace_id, page_id, message)? {
            MlsProcessed::Application(bytes) => Ok(bytes),
            MlsProcessed::Commit => Err(CryptoError::Mls(
                "expected an application message, got a commit".to_string(),
            )),
        }
    }

    /// Export a 32-byte page content key from the current MLS epoch.
    pub fn export_page_key(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> Result<String, CryptoError> {
        self.check_workspace_page(workspace_id, page_id)?;
        let group = self
            .groups
            .get(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let context = format!("{workspace_id}:{page_id}");
        let secret = group
            .export_secret(
                self.provider.crypto(),
                "ion-of-notes page key",
                context.as_bytes(),
                KEY_BYTES,
            )
            .map_err(|error| CryptoError::Mls(format!("export page key: {error:?}")))?;
        Ok(BASE64.encode(secret.as_slice()))
    }

    /// Compatibility alias used by callers comparing epoch keys.
    pub fn epoch_key(&self, workspace_id: &str, page_id: &str) -> Result<String, CryptoError> {
        self.export_page_key(workspace_id, page_id)
    }

    pub fn page_epoch(&self, page_id: &str) -> Result<u64, CryptoError> {
        let group = self
            .groups
            .get(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        Ok(group.epoch().as_u64())
    }

    pub fn page_credentials(&self, page_id: &str) -> Result<Vec<String>, CryptoError> {
        let group = self
            .groups
            .get(page_id)
            .ok_or_else(|| CryptoError::Mls(format!("page group {page_id} not found")))?;
        let mut credentials: Vec<String> = group
            .members()
            .map(|member| {
                String::from_utf8_lossy(member.credential.serialized_content()).into_owned()
            })
            .collect();
        credentials.sort();
        Ok(credentials)
    }

    pub fn is_active(&self, page_id: &str) -> bool {
        self.groups.get(page_id).is_some_and(MlsGroup::is_active)
    }

    pub fn page_lifecycle(&self, page_id: &str) -> MlsGroupLifecycle {
        match self.groups.get(page_id) {
            None => MlsGroupLifecycle::Absent,
            Some(group) if group.is_active() => MlsGroupLifecycle::Active,
            Some(_) => MlsGroupLifecycle::Removed,
        }
    }

    fn check_workspace_page(&self, workspace_id: &str, page_id: &str) -> Result<(), CryptoError> {
        if workspace_id != self.identity.workspace_id {
            return Err(CryptoError::InvalidParameters(
                "workspace id does not match this device identity".to_string(),
            ));
        }
        if page_id.is_empty() || page_id.len() > MAX_DEVICE_ID_LEN || page_id.contains('\0') {
            return Err(CryptoError::InvalidParameters(
                "page id is invalid".to_string(),
            ));
        }
        Ok(())
    }
}

const MAX_SYNC_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;
const SYNC_HASH_BYTES: usize = 32;

/// Trusted/remote head of an encrypted page sync log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncHead {
    pub workspace_id: String,
    pub page_id: String,
    pub seq: u64,
    pub entry_hash: String,
}

/// One signed encrypted CRDT update in a page's sync log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedSyncUpdate {
    pub seq: u64,
    pub page_id: String,
    pub key_epoch: u64,
    pub author_device_id: String,
    pub payload: String,
    pub previous_hash: String,
    pub entry_hash: String,
    pub signature: String,
}

/// Server response for a sync cursor query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedSyncPage {
    pub entries: Vec<EncryptedSyncUpdate>,
    pub head: Option<SyncHead>,
}

fn sync_canonical_bytes(
    workspace_id: &str,
    page_id: &str,
    seq: u64,
    key_epoch: u64,
    author_device_id: &str,
    payload: &str,
    previous_hash: &str,
) -> Vec<u8> {
    format!(
        "ion-of-notes:e2ee:sync-entry:v1\n{workspace_id}\n{page_id}\n{seq}\n{key_epoch}\n{author_device_id}\n{payload}\n{previous_hash}"
    )
    .into_bytes()
}

fn sha256_base64(bytes: &[u8]) -> Result<String, CryptoError> {
    let provider = OpenMlsRustCrypto::default();
    let digest = provider
        .crypto()
        .hash(openmls_traits::types::HashType::Sha2_256, bytes)
        .map_err(|_| CryptoError::KeyDerivation)?;
    Ok(BASE64.encode(digest))
}

fn sync_entry_hash(canonical: &[u8], signature: &str) -> Result<String, CryptoError> {
    let mut bytes = Vec::with_capacity(canonical.len() + 1 + signature.len());
    bytes.extend_from_slice(canonical);
    bytes.push(0);
    bytes.extend_from_slice(signature.as_bytes());
    sha256_base64(&bytes)
}

/// Create and sign one sync update; `payload` is opaque base64 ciphertext.
#[allow(clippy::too_many_arguments)]
pub fn create_sync_update(
    identity: &DeviceIdentity,
    workspace_id: &str,
    page_id: &str,
    seq: u64,
    key_epoch: u64,
    payload: &str,
    previous_hash: &str,
) -> Result<EncryptedSyncUpdate, CryptoError> {
    if workspace_id != identity.workspace_id {
        return Err(CryptoError::Sync(
            "workspace does not match the signing device".to_string(),
        ));
    }
    if page_id.is_empty() || page_id.len() > MAX_DEVICE_ID_LEN || page_id.contains('\0') {
        return Err(CryptoError::Sync("invalid sync page id".to_string()));
    }
    let payload_bytes = BASE64
        .decode(payload)
        .map_err(|_| CryptoError::Sync("sync payload is not base64".to_string()))?;
    if payload_bytes.len() > MAX_SYNC_PAYLOAD_BYTES {
        return Err(CryptoError::Sync(
            "sync payload exceeds size limit".to_string(),
        ));
    }
    validate_previous_hash(previous_hash)?;
    let canonical = sync_canonical_bytes(
        workspace_id,
        page_id,
        seq,
        key_epoch,
        &identity.device_id,
        payload,
        previous_hash,
    );
    let signature = identity.sign(&canonical)?;
    let entry_hash = sync_entry_hash(&canonical, &signature)?;
    Ok(EncryptedSyncUpdate {
        seq,
        page_id: page_id.to_string(),
        key_epoch,
        author_device_id: identity.device_id.clone(),
        payload: payload.to_string(),
        previous_hash: previous_hash.to_string(),
        entry_hash,
        signature,
    })
}

fn validate_previous_hash(previous_hash: &str) -> Result<(), CryptoError> {
    if previous_hash.is_empty() {
        return Ok(());
    }
    let bytes = BASE64
        .decode(previous_hash)
        .map_err(|_| CryptoError::Sync("previous_hash is not base64".to_string()))?;
    if bytes.len() != SYNC_HASH_BYTES {
        return Err(CryptoError::Sync(
            "previous_hash has the wrong length".to_string(),
        ));
    }
    Ok(())
}

/// Verify one update's fields, signature, previous hash shape and entry hash.
pub fn verify_sync_update(
    update: &EncryptedSyncUpdate,
    workspace_id: &str,
    signing_key: &str,
) -> Result<(), CryptoError> {
    if update.page_id.is_empty()
        || update.page_id.len() > MAX_DEVICE_ID_LEN
        || update.page_id.contains('\0')
    {
        return Err(CryptoError::Sync("invalid sync page id".to_string()));
    }
    let payload = BASE64
        .decode(&update.payload)
        .map_err(|_| CryptoError::Sync("sync payload is not base64".to_string()))?;
    if payload.len() > MAX_SYNC_PAYLOAD_BYTES {
        return Err(CryptoError::Sync(
            "sync payload exceeds size limit".to_string(),
        ));
    }
    validate_previous_hash(&update.previous_hash)?;
    let canonical = sync_canonical_bytes(
        workspace_id,
        &update.page_id,
        update.seq,
        update.key_epoch,
        &update.author_device_id,
        &update.payload,
        &update.previous_hash,
    );
    DeviceIdentity::verify_signature(signing_key, &canonical, &update.signature)
        .map_err(|_| CryptoError::Sync("invalid sync update signature".to_string()))?;
    let expected_hash = sync_entry_hash(&canonical, &update.signature)?;
    if expected_hash != update.entry_hash {
        return Err(CryptoError::Sync("sync entry hash mismatch".to_string()));
    }
    Ok(())
}

/// Verify a contiguous update range from a cursor/trusted start head.
pub fn verify_sync_chain(
    updates: &[EncryptedSyncUpdate],
    workspace_id: &str,
    page_id: &str,
    start: Option<&SyncHead>,
    device_keys: &BTreeMap<String, String>,
) -> Result<Option<SyncHead>, CryptoError> {
    let mut next_seq = 0u64;
    let mut previous_hash = String::new();
    if let Some(start) = start {
        if start.workspace_id != workspace_id || start.page_id != page_id {
            return Err(CryptoError::Sync(
                "trusted sync head belongs to another workspace/page".to_string(),
            ));
        }
        next_seq = start
            .seq
            .checked_add(1)
            .ok_or_else(|| CryptoError::Sync("sync sequence overflow".to_string()))?;
        previous_hash = start.entry_hash.clone();
    }
    for update in updates {
        if update.page_id != page_id {
            return Err(CryptoError::Sync(format!(
                "update page {} does not match {page_id}",
                update.page_id
            )));
        }
        if update.seq != next_seq {
            return Err(CryptoError::Sync(format!(
                "expected sync sequence {next_seq}, got {}",
                update.seq
            )));
        }
        if update.previous_hash != previous_hash {
            return Err(CryptoError::Sync(format!(
                "sync chain broken at sequence {}",
                update.seq
            )));
        }
        let signing_key = device_keys.get(&update.author_device_id).ok_or_else(|| {
            CryptoError::Sync(format!(
                "unknown sync author device {}",
                update.author_device_id
            ))
        })?;
        verify_sync_update(update, workspace_id, signing_key)?;
        previous_hash = update.entry_hash.clone();
        next_seq = next_seq
            .checked_add(1)
            .ok_or_else(|| CryptoError::Sync("sync sequence overflow".to_string()))?;
    }
    if updates.is_empty() {
        return Ok(start.cloned());
    }
    Ok(Some(SyncHead {
        workspace_id: workspace_id.to_string(),
        page_id: page_id.to_string(),
        seq: next_seq - 1,
        entry_hash: previous_hash,
    }))
}

/// Reject a presented head older than (or conflicting with) the trusted head.
pub fn check_sync_head(trusted: &SyncHead, presented: &SyncHead) -> Result<(), CryptoError> {
    if trusted.workspace_id != presented.workspace_id || trusted.page_id != presented.page_id {
        return Err(CryptoError::Sync(
            "sync heads belong to different workspace/page".to_string(),
        ));
    }
    if presented.seq < trusted.seq {
        return Err(CryptoError::Sync(format!(
            "rollback detected: trusted seq {}, presented seq {}",
            trusted.seq, presented.seq
        )));
    }
    if presented.seq == trusted.seq && presented.entry_hash != trusted.entry_hash {
        return Err(CryptoError::Sync(
            "equivocation detected at the same sync sequence".to_string(),
        ));
    }
    Ok(())
}

/// Detect two peer/local heads disagreeing at the same sequence.
pub fn detect_equivocation(left: &SyncHead, right: &SyncHead) -> Result<(), CryptoError> {
    if left.workspace_id != right.workspace_id || left.page_id != right.page_id {
        return Err(CryptoError::Sync(
            "sync heads belong to different workspace/page".to_string(),
        ));
    }
    if left.seq == right.seq && left.entry_hash != right.entry_hash {
        return Err(CryptoError::Sync(
            "equivocation detected: peers disagree at the same sequence".to_string(),
        ));
    }
    Ok(())
}

/// Decrypt all encrypted page records locally with the workspace key.
pub fn decrypt_workspace_pages(
    workspace_key: &str,
    workspace_id: &str,
    pages: &[EncryptedE2eePage],
) -> Result<Vec<Page>, CryptoError> {
    let mut decrypted = Vec::with_capacity(pages.len());
    for record in pages {
        let page_key = derive_page_key(workspace_key, workspace_id, &record.page_id)?;
        decrypted.push(decrypt_page_content(
            &record.blob,
            &page_key,
            workspace_id,
            &record.page_id,
        )?);
    }
    Ok(decrypted)
}

/// Search decrypted E2EE page records locally (no server request).
pub fn search_e2ee_pages(
    workspace_key: &str,
    workspace_id: &str,
    pages: &[EncryptedE2eePage],
    query: &str,
) -> Result<Vec<SearchResult>, CryptoError> {
    let decrypted = decrypt_workspace_pages(workspace_key, workspace_id, pages)?;
    let mut workspace = Workspace::default();
    workspace.name = "e2ee-local-search".to_string();
    workspace.pages = decrypted;
    Ok(workspace.search(query))
}

/// Local AI (for example Ollama) processes decrypted content only on the client.
pub fn local_ai_allowed(_mode: WorkspaceContentMode) -> bool {
    true
}

/// Server-side AI is only allowed for conventional workspaces unless the user
/// explicitly discloses plaintext for the request.
pub fn server_ai_allowed(mode: WorkspaceContentMode, explicit_plaintext_disclosure: bool) -> bool {
    mode == WorkspaceContentMode::Conventional || explicit_plaintext_disclosure
}
