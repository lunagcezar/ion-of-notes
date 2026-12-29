use super::{Client, ClientError, Method, RequestTransport, encode_body};
use crate::auth::{AccountProfile, EmailTestStatus};
use serde_json::json;

const ACCOUNT: &str = "/api/v2/auth/account";

impl<A: RequestTransport> Client<A> {
    pub fn account_profile(&mut self) -> Result<AccountProfile, ClientError> {
        let request = self.v2_request(Method::Get, ACCOUNT, None)?;
        self.call_v2(request)
    }

    pub fn set_preferred_name(&mut self, name: &str) -> Result<(), ClientError> {
        self.write_account(Method::Patch, ACCOUNT, json!({ "name": name }))
    }

    pub fn set_profile_avatar(
        &mut self,
        avatar: Option<crate::model::ProfileAvatar>,
    ) -> Result<(), ClientError> {
        self.write_account(
            Method::Patch,
            ACCOUNT,
            json!({ "avatar": avatar.map(String::from).unwrap_or_default() }),
        )
    }

    pub fn set_email_notifications(&mut self, enabled: bool) -> Result<(), ClientError> {
        self.write_account(
            Method::Patch,
            ACCOUNT,
            json!({ "email_notifications": enabled }),
        )
    }

    pub fn set_weekly_digest(&mut self, enabled: bool) -> Result<(), ClientError> {
        self.write_account(Method::Patch, ACCOUNT, json!({ "weekly_digest": enabled }))
    }

    pub fn set_page_update_digest(&mut self, enabled: bool) -> Result<(), ClientError> {
        self.write_account(
            Method::Patch,
            ACCOUNT,
            json!({ "page_update_digest": enabled }),
        )
    }

    pub fn set_page_follow(&mut self, page_id: &str, enabled: bool) -> Result<(), ClientError> {
        self.write_account(
            Method::Patch,
            ACCOUNT,
            json!({ "page_follow": { "page_id": page_id, "enabled": enabled } }),
        )
    }

    pub fn send_test_email(&mut self) -> Result<EmailTestStatus, ClientError> {
        let request = self.v2_request(Method::Post, "/api/v2/auth/account/email-test", None)?;
        self.call_v2(request)
    }

    pub fn delete_own_account(&mut self, email: &str) -> Result<(), ClientError> {
        self.write_account(Method::Delete, ACCOUNT, json!({ "email": email }))
    }

    pub fn revoke_other_sessions(&mut self, session_id: Option<&str>) -> Result<(), ClientError> {
        self.write_account(
            Method::Post,
            "/api/v2/auth/account/sessions",
            json!({ "session_id": session_id }),
        )
    }

    fn write_account(
        &mut self,
        method: Method,
        path: &str,
        input: serde_json::Value,
    ) -> Result<(), ClientError> {
        let request = self.v2_request(method, path, Some(encode_body(&input)?))?;
        self.call_v2::<String>(request)?;
        Ok(())
    }
}
