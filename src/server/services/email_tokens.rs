//! Email verification and self-service password reset tokens (spec-348).

use crate::auth::{self, EmailToken, EmailTokenPurpose};
use crate::model::now_iso;
use crate::server::contract::{CODE_INTERNAL, CODE_VALIDATION_ERROR};
use crate::server::response::{json, parse_body, v2_error};
use crate::server::{ApiRequest, ApiResponse, Envelope, Method, WorkspaceServer};
use serde::Deserialize;
use std::time::{Duration, Instant};

const VERIFY_TOKEN_MINUTES: i64 = 24 * 60;
const RESET_TOKEN_MINUTES: i64 = 60;
const TOKEN_REQUEST_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
struct ForgotPasswordInput {
    email: String,
}

#[derive(Deserialize)]
struct ResetPasswordInput {
    token: String,
    new_password: String,
}

#[derive(Deserialize)]
struct VerifyEmailInput {
    token: String,
}

impl WorkspaceServer {
    /// Configure the public base URL used in actionable email links.
    pub fn set_public_url(&mut self, url: impl Into<String>) {
        let url = url.into();
        let trimmed = url.trim().trim_end_matches('/');
        self.public_url = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }

    fn public_url(&self) -> String {
        self.public_url
            .clone()
            .unwrap_or_else(|| "http://localhost:8787".to_string())
    }

    fn can_send_account_email(&self) -> bool {
        self.requires_auth() && self.notification_emails.is_some()
    }

    fn issue_email_token(
        &mut self,
        email: &str,
        purpose: EmailTokenPurpose,
        minutes: i64,
    ) -> Result<String, String> {
        let now = now_iso();
        let raw = auth::new_email_token();
        let token = EmailToken {
            token_hash: auth::hash_token(&raw),
            email: email.to_ascii_lowercase(),
            purpose,
            created_at: now.clone(),
            expires_at: auth::email_token_expiry(minutes),
            consumed_at: None,
        };
        self.persistence
            .auth_store
            .save_email_token(&token)
            .map_err(|error| error.to_string())?;
        if let Err(error) = self.persistence.auth_store.prune_email_tokens(&now) {
            tracing::warn!(kind = ?error.kind(), "could not prune email tokens");
        }
        Ok(raw)
    }

    /// Queue a verification email for a newly registered account.
    pub(in crate::server) fn queue_verification_email(&mut self, email: &str) {
        if !self.can_send_account_email() {
            return;
        }
        let raw = match self.issue_email_token(
            email,
            EmailTokenPurpose::VerifyEmail,
            VERIFY_TOKEN_MINUTES,
        ) {
            Ok(raw) => raw,
            Err(error) => {
                tracing::warn!(%error, "could not store verification token");
                return;
            }
        };
        let link = format!("{}/app?verify_email={raw}", self.public_url());
        let subject = "Verify your ion-of-notes email address";
        let body = format!(
            "Verify your ion-of-notes email address by opening this link:\n\n{link}\n\nOr enter this token when prompted:\n{raw}\n\nThis link expires in 24 hours. If you did not create this account, ignore this message."
        );
        if !self.queue_account_email(
            email,
            subject,
            &body,
            &format!("verify/{}", auth::hash_token(&raw)),
        ) {
            tracing::warn!("verification email queue unavailable");
        }
    }

    fn cooldown_allows(&mut self, email: &str, now: Instant) -> bool {
        if self.email_token_requests.len() > 4096 {
            self.email_token_requests.clear();
        }
        match self.email_token_requests.get(email) {
            Some(last) if now.duration_since(*last) < TOKEN_REQUEST_COOLDOWN => false,
            _ => {
                self.email_token_requests.insert(email.to_string(), now);
                true
            }
        }
    }

    /// Public password-reset request endpoint (non-enumerating).
    pub(super) fn forgot_password(
        &mut self,
        request: &ApiRequest,
        request_id: &str,
    ) -> ApiResponse {
        let input = match parse_body::<ForgotPasswordInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
            }
        };
        let email = input.email.trim().to_lowercase();
        if email.is_empty() {
            return v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "email is required",
                request_id,
                None,
            );
        }
        let allowed = self.cooldown_allows(&email, Instant::now());
        let account = self
            .persistence
            .auth_store
            .find_account(&email)
            .ok()
            .flatten();
        if allowed
            && account.is_some()
            && self.can_send_account_email()
            && let Ok(raw) = self.issue_email_token(
                &email,
                EmailTokenPurpose::ResetPassword,
                RESET_TOKEN_MINUTES,
            )
        {
            let link = format!("{}/app?reset_password={raw}", self.public_url());
            let subject = "Reset your ion-of-notes password";
            let body = format!(
                "Someone requested a password reset for your ion-of-notes account.\n\nOpen this link:\n{link}\n\nOr enter this token in the reset form:\n{raw}\n\nThis link expires in 60 minutes. If you did not request it, ignore this message; your password remains unchanged."
            );
            if !self.queue_account_email(
                &email,
                subject,
                &body,
                &format!("reset/{}", auth::hash_token(&raw)),
            ) {
                tracing::warn!("password reset email queue unavailable");
            }
        }
        json(
            200,
            Envelope::ok(serde_json::json!({
                "status": "requested",
            })),
        )
    }

    /// Public password-reset completion endpoint.
    pub(super) fn reset_password_with_token(
        &mut self,
        request: &ApiRequest,
        request_id: &str,
    ) -> ApiResponse {
        let input = match parse_body::<ResetPasswordInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
            }
        };
        if input.new_password.chars().count() < 8 {
            return v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "password must be at least 8 characters",
                request_id,
                None,
            );
        }
        let now = now_iso();
        let token = match self.persistence.auth_store.consume_email_token(
            &auth::hash_token(input.token.trim()),
            EmailTokenPurpose::ResetPassword,
            &now,
        ) {
            Ok(Some(token)) => token,
            Ok(None) => {
                return v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "invalid or expired token",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        let mut account = match self.persistence.auth_store.find_account(&token.email) {
            Ok(Some(account)) => account,
            Ok(None) => {
                return v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "invalid or expired token",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        account.password_hash = match auth::hash_password(&input.new_password) {
            Ok(hash) => hash,
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error, request_id, None);
            }
        };
        if let Err(error) = self.persistence.auth_store.upsert_account(&account) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        if let Err(error) = self.revoke_member_sessions(&account.member_id) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        json(
            200,
            Envelope::ok(serde_json::json!({
                "status": "password_reset",
            })),
        )
    }

    /// Public email-verification completion endpoint.
    pub(super) fn verify_email(&mut self, request: &ApiRequest, request_id: &str) -> ApiResponse {
        let input = match parse_body::<VerifyEmailInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
            }
        };
        let now = now_iso();
        let token = match self.persistence.auth_store.consume_email_token(
            &auth::hash_token(input.token.trim()),
            EmailTokenPurpose::VerifyEmail,
            &now,
        ) {
            Ok(Some(token)) => token,
            Ok(None) => {
                return v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "invalid or expired token",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        if let Err(error) = self.persistence.auth_store.set_email_verified(&token.email) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        json(
            200,
            Envelope::ok(serde_json::json!({
                "status": "verified",
            })),
        )
    }

    /// Dispatch the unauthenticated email-token routes before the auth pipeline.
    pub(in crate::server) fn handle_public_email_token_routes(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
    ) -> Option<ApiResponse> {
        if request.method != Method::Post {
            return None;
        }
        match path {
            "/api/v2/auth/password/forgot" => Some(self.forgot_password(request, request_id)),
            "/api/v2/auth/password/reset" => {
                Some(self.reset_password_with_token(request, request_id))
            }
            "/api/v2/auth/verify-email" => Some(self.verify_email(request, request_id)),
            _ => None,
        }
    }
}
