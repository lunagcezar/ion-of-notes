//! Client calls for optional E2EE workspace management (specs 605-609).

use super::*;
use crate::model::{
    DeviceEnrollmentInput, DeviceRecord, DeviceRevocationImpact, DeviceVerificationChallenge,
    DeviceVerificationComplete, DeviceVerificationConfirmInput, DeviceVerificationCreateInput,
    E2eeModeInput, EncryptedE2eePage, EncryptedE2eePageInput, EncryptedRecoveryInput,
    EncryptedRecoveryRecord, WorkspaceContentMode,
};

impl<A: RequestTransport> Client<A> {
    fn parse_e2ee_mode(value: serde_json::Value) -> Result<WorkspaceContentMode, ClientError> {
        match value.get("mode").and_then(|mode| mode.as_str()) {
            Some("conventional") => Ok(WorkspaceContentMode::Conventional),
            Some("e2ee") => Ok(WorkspaceContentMode::E2ee),
            other => Err(ClientError::Decode(format!(
                "unknown E2EE workspace mode: {other:?}"
            ))),
        }
    }

    pub fn e2ee_mode_v2(&mut self) -> Result<WorkspaceContentMode, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/mode", None)?;
        let value: serde_json::Value = self.call_v2(request)?;
        Self::parse_e2ee_mode(value)
    }

    pub fn set_e2ee_mode_v2(
        &mut self,
        mode: WorkspaceContentMode,
    ) -> Result<WorkspaceContentMode, ClientError> {
        let body = encode_body(&E2eeModeInput { mode })?;
        let request = self.v2_request(Method::Put, "/api/v2/e2ee/mode", Some(body))?;
        let value: serde_json::Value = self.call_v2(request)?;
        Self::parse_e2ee_mode(value)
    }

    pub fn enroll_e2ee_device_v2(
        &mut self,
        input: &DeviceEnrollmentInput,
    ) -> Result<DeviceRecord, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(Method::Post, "/api/v2/e2ee/devices", Some(body))?;
        self.call_v2(request)
    }

    pub fn revoke_e2ee_device_v2(
        &mut self,
        id: &str,
        input: &crate::model::DeviceRevocationInput,
    ) -> Result<DeviceRecord, ClientError> {
        let path = format!("/api/v2/e2ee/devices/{}", url_encode(id));
        let request = self.v2_request(Method::Delete, path, Some(encode_body(input)?))?;
        self.call_v2(request)
    }

    pub fn list_e2ee_devices_v2(&mut self) -> Result<Vec<DeviceRecord>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/devices", None)?;
        self.call_v2(request)
    }

    pub fn revocation_impact_e2ee_device_v2(
        &mut self,
        id: &str,
    ) -> Result<DeviceRevocationImpact, ClientError> {
        let path = format!("/api/v2/e2ee/devices/{}/revocation-impact", url_encode(id));
        let request = self.v2_request(Method::Get, path, None)?;
        self.call_v2(request)
    }

    pub fn list_e2ee_verifications_v2(
        &mut self,
    ) -> Result<Vec<DeviceVerificationChallenge>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/verifications", None)?;
        self.call_v2(request)
    }

    pub fn create_e2ee_verification_v2(
        &mut self,
        input: &DeviceVerificationCreateInput,
    ) -> Result<DeviceVerificationChallenge, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(Method::Post, "/api/v2/e2ee/verifications", Some(body))?;
        self.call_v2(request)
    }

    pub fn ack_e2ee_verification_v2(
        &mut self,
        challenge_id: &str,
        input: &DeviceVerificationConfirmInput,
    ) -> Result<DeviceVerificationChallenge, ClientError> {
        let body = encode_body(input)?;
        let path = format!(
            "/api/v2/e2ee/verifications/{}/ack",
            url_encode(challenge_id)
        );
        let request = self.v2_request(Method::Post, path, Some(body))?;
        self.call_v2(request)
    }

    pub fn confirm_e2ee_verification_v2(
        &mut self,
        challenge_id: &str,
        input: &DeviceVerificationConfirmInput,
    ) -> Result<DeviceVerificationComplete, ClientError> {
        self.confirm_with_envelope(
            challenge_id,
            &crate::model::DeviceConfirmation {
                confirmation: input.clone(),
                key_envelope: None,
            },
        )
    }

    pub(crate) fn confirm_with_envelope(
        &mut self,
        challenge_id: &str,
        input: &crate::model::DeviceConfirmation,
    ) -> Result<DeviceVerificationComplete, ClientError> {
        let body = encode_body(input)?;
        let path = format!(
            "/api/v2/e2ee/verifications/{}/confirm",
            url_encode(challenge_id)
        );
        let request = self.v2_request(Method::Post, path, Some(body))?;
        self.call_v2(request)
    }

    pub fn put_e2ee_recovery_v2(
        &mut self,
        input: &EncryptedRecoveryInput,
    ) -> Result<EncryptedRecoveryRecord, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(Method::Put, "/api/v2/e2ee/recovery", Some(body))?;
        self.call_v2(request)
    }

    pub fn get_e2ee_recovery_v2(&mut self) -> Result<EncryptedRecoveryRecord, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/recovery", None)?;
        self.call_v2(request)
    }

    pub fn put_e2ee_attachment_v2(
        &mut self,
        id: &str,
        input: &crate::model::EncryptedAttachmentInput,
    ) -> Result<crate::model::EncryptedAttachmentRecord, ClientError> {
        let request = self.v2_request(
            Method::Put,
            format!("/api/v2/e2ee/attachments/{}", url_encode(id)),
            Some(encode_body(input)?),
        )?;
        self.call_v2(request)
    }

    pub fn get_e2ee_attachment_v2(
        &mut self,
        id: &str,
    ) -> Result<crate::model::EncryptedAttachmentRecord, ClientError> {
        let request = self.v2_request(
            Method::Get,
            format!("/api/v2/e2ee/attachments/{}", url_encode(id)),
            None,
        )?;
        self.call_v2(request)
    }

    pub fn list_e2ee_pages_v2(&mut self) -> Result<Vec<EncryptedE2eePage>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/pages", None)?;
        self.call_v2(request)
    }

    pub fn put_e2ee_page_v2(
        &mut self,
        page_id: &str,
        input: &EncryptedE2eePageInput,
    ) -> Result<EncryptedE2eePage, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(
            Method::Put,
            format!("/api/v2/e2ee/pages/{}", url_encode(page_id)),
            Some(body),
        )?;
        self.call_v2(request)
    }

    pub fn delete_e2ee_page_v2(&mut self, page_id: &str) -> Result<String, ClientError> {
        let request = self.v2_request(
            Method::Delete,
            format!("/api/v2/e2ee/pages/{}", url_encode(page_id)),
            None,
        )?;
        self.call_v2(request)
    }
}

impl<A: RequestTransport> Client<A> {
    pub fn list_mls_pages_v2(
        &mut self,
    ) -> Result<Vec<crate::e2ee::sharing::MlsSharedPage>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/mls/pages", None)?;
        self.call_v2(request)
    }

    pub fn list_mls_packages_v2(
        &mut self,
    ) -> Result<Vec<crate::e2ee::sharing::MlsPackage>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/e2ee/mls/key-packages", None)?;
        self.call_v2(request)
    }

    pub fn mutate_mls_v2(
        &mut self,
        input: &crate::e2ee::sharing::MlsRequest,
    ) -> Result<Option<crate::e2ee::sharing::MlsSharedPage>, ClientError> {
        let request = self.v2_request(
            Method::Post,
            "/api/v2/e2ee/mls/mutations",
            Some(encode_body(input)?),
        )?;
        let result: crate::e2ee::sharing::MlsMutationResult = self.call_v2(request)?;
        Ok(result.page)
    }
}
