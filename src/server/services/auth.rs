//! Owned auth/account/session service and v2 auth routes (spec-374).

use std::io;

use super::super::contract::{
    CODE_CONFLICT, CODE_INTERNAL, CODE_INVALID_JSON, CODE_NOT_FOUND, CODE_RESTRICTED_RESOURCE,
    CODE_UNAUTHORIZED, CODE_VALIDATION_ERROR, ConnectionKind,
};
use super::super::error::{HandlerResult, fail, ok};
use super::super::response::{json, parse_body, v2_error};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::auth::{
    self, Account, ApiToken, ApiTokenCreated, ApiTokenInput, AuthStore, EmailToken,
    EmailTokenPurpose, LoginInput, Session, SessionInfo, SessionResponse,
};
use crate::collab::{Member, MembershipRecovery};
use crate::model::now_iso;
use serde::Deserialize;

/// Owns the auth store and the auth use-case helpers extracted from
/// `WorkspaceServer` (spec-374).
pub(crate) struct AuthService {
    store: Box<dyn AuthStore>,
}

impl AuthService {
    /// A fixed Argon2id PHC hash used to spend the same time on an unknown
    /// email as on a wrong password.
    const DUMMY_PASSWORD_HASH: &'static str = "$argon2id$v=19$m=19456,t=2,p=1$eNIxuRokkbdzdfoxHu4L5A$4E/l20JT6e/N/w/QRO3naDcbmqS7GDcU2FvibgIbQOc";

    pub(crate) fn new(store: Box<dyn AuthStore>) -> Self {
        Self { store }
    }

    pub(crate) fn validate_new_password(password: &str) -> Result<(), &'static str> {
        if password.chars().count() < 8 {
            return Err("password must be at least 8 characters");
        }
        Ok(())
    }

    pub(crate) fn hash_password(password: &str) -> Result<String, String> {
        auth::hash_password(password)
    }

    pub(crate) fn requires_auth(&self) -> bool {
        self.store.requires_auth()
    }

    pub(crate) fn find_account(&self, email: &str) -> io::Result<Option<Account>> {
        self.store.find_account(email)
    }

    pub(crate) fn upsert_account(&self, account: &Account) -> io::Result<()> {
        self.store.upsert_account(account)
    }

    pub(crate) fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        self.store.find_session(token_hash)
    }

    pub(crate) fn find_api_token(&self, token_hash: &str) -> io::Result<Option<ApiToken>> {
        self.store.find_api_token(token_hash)
    }

    pub(crate) fn save_api_token(&self, token: &ApiToken) -> io::Result<()> {
        self.store.save_api_token(token)
    }

    pub(crate) fn list_api_tokens(&self, member_id: &str) -> io::Result<Vec<ApiToken>> {
        self.store.list_api_tokens(member_id)
    }

    pub(crate) fn delete_api_token(&self, member_id: &str, token_id: &str) -> io::Result<bool> {
        self.store.delete_api_token(member_id, token_id)
    }

    pub(crate) fn delete_session(&self, token_hash: &str) -> io::Result<()> {
        self.store.delete_session(token_hash)
    }

    pub(crate) fn delete_member_sessions(&self, member_id: &str) -> io::Result<()> {
        self.store.delete_member_sessions(member_id)
    }

    pub(crate) fn member_sessions(&self, member_id: &str) -> io::Result<Vec<Session>> {
        self.store.member_sessions(member_id)
    }

    pub(crate) fn delete_account(&self, member_id: &str) -> io::Result<()> {
        self.store.delete_account(member_id)
    }

    pub(crate) fn save_email_token(&self, token: &EmailToken) -> io::Result<()> {
        self.store.save_email_token(token)
    }

    pub(crate) fn consume_email_token(
        &self,
        token_hash: &str,
        purpose: EmailTokenPurpose,
        now: &str,
    ) -> io::Result<Option<EmailToken>> {
        self.store.consume_email_token(token_hash, purpose, now)
    }

    pub(crate) fn prune_email_tokens(&self, now: &str) -> io::Result<()> {
        self.store.prune_email_tokens(now)
    }

    pub(crate) fn email_verified(&self, email: &str) -> io::Result<bool> {
        self.store.email_verified(email)
    }

    pub(crate) fn set_email_verified(&self, email: &str) -> io::Result<()> {
        self.store.set_email_verified(email)
    }

    /// Verify an email/password pair. Unknown emails still pay one dummy hash
    /// verification to avoid user enumeration; storage failures propagate.
    pub(crate) fn verify_login(&self, email: &str, password: &str) -> io::Result<Option<Account>> {
        if let Err(error) = self.store.prune_sessions(&now_iso()) {
            tracing::warn!(kind = ?error.kind(), "could not prune expired sessions");
        }
        let Some(account) = self.store.find_account(email)? else {
            let _ = auth::verify_password(Self::DUMMY_PASSWORD_HASH, password);
            return Ok(None);
        };
        if !auth::verify_password(&account.password_hash, password) {
            return Ok(None);
        }
        Ok(Some(account))
    }

    /// Persist a fresh opaque session for one member and return its payload.
    pub(crate) fn create_session(&self, member: &Member) -> io::Result<SessionResponse> {
        let token = auth::new_session_token();
        let session = Session {
            token_hash: auth::hash_token(&token),
            member_id: member.id.clone(),
            created_at: now_iso(),
            expires_at: auth::session_expiry(),
        };
        self.store.save_session(&session)?;
        Ok(SessionResponse {
            token,
            expires_at: session.expires_at,
            member_id: member.id.clone(),
            email: member.email.clone(),
            name: member.name.clone(),
        })
    }

    /// Resolve a stored session by token hash, removing expired entries.
    pub(crate) fn resolve_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        let Some(session) = self.store.find_session(token_hash)? else {
            return Ok(None);
        };
        if auth::session_is_expired(&session) {
            let _ = self.store.delete_session(token_hash);
            return Ok(None);
        }
        Ok(Some(session))
    }

    /// Revoke the session associated with one bearer token.
    pub(crate) fn logout_token(&self, token: &str) -> io::Result<()> {
        self.store.delete_session(&auth::hash_token(token))
    }
}

#[derive(Deserialize)]
struct RegisterInput {
    email: String,
    password: String,
    #[serde(default)]
    invite_token: String,
}

#[derive(Deserialize)]
struct ChangePasswordInput {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
struct ResetPasswordInput {
    email: String,
    new_password: String,
}

impl WorkspaceServer {
    /// `POST /api/v2/auth/login`: verify an account and create a session.
    pub(in crate::server) fn login(
        &mut self,
        request: &ApiRequest,
        request_id: &str,
    ) -> ApiResponse {
        let input = match parse_body::<LoginInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_INVALID_JSON, message, request_id, None);
            }
        };
        if input.email.trim().is_empty() || input.password.is_empty() {
            return v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "email and password are required",
                request_id,
                None,
            );
        }
        let email = input.email.trim().to_lowercase();
        let account = match self.auth.verify_login(&email, &input.password) {
            Ok(Some(account)) => account,
            Ok(None) => {
                return v2_error(
                    401,
                    CODE_UNAUTHORIZED,
                    "invalid email or password",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.id == account.member_id)
            .cloned()
        else {
            return v2_error(
                401,
                CODE_UNAUTHORIZED,
                "account has no workspace member",
                request_id,
                None,
            );
        };
        // Sessions are resolved from the auth store on every request; do not
        // retain one connection object per login (spec-073).
        match self.auth.create_session(&member) {
            Ok(session) => json(200, Envelope::ok(session)),
            Err(error) => v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None),
        }
    }

    /// Create one persisted session and its response payload.
    fn issue_session(&mut self, member: &Member) -> Result<SessionResponse, String> {
        self.auth
            .create_session(member)
            .map_err(|error| error.to_string())
    }

    /// `POST /api/v2/auth/register`: an invited member claims an account with a
    /// first password and is logged in (spec-152).
    pub(in crate::server) fn register(
        &mut self,
        request: &ApiRequest,
        request_id: &str,
    ) -> ApiResponse {
        let input = match parse_body::<RegisterInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_INVALID_JSON, message, request_id, None);
            }
        };
        if !self.requires_auth() {
            return v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "registration is disabled for the local demo server",
                request_id,
                None,
            );
        }
        if let Err(message) = AuthService::validate_new_password(&input.password) {
            return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
        }
        let email = input.email.trim().to_lowercase();
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.email.eq_ignore_ascii_case(&email))
            .cloned()
        else {
            return v2_error(
                403,
                CODE_UNAUTHORIZED,
                "registration is not available for this email",
                request_id,
                None,
            );
        };
        let existing_account = match self.auth.find_account(&email) {
            Ok(account) => account,
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        let orphan_account = existing_account.as_ref().filter(|account| {
            !self
                .collab
                .members
                .iter()
                .any(|member| member.id == account.member_id)
        });
        if existing_account.is_some() && orphan_account.is_none() {
            return v2_error(
                409,
                CODE_CONFLICT,
                "an account already exists for this email",
                request_id,
                None,
            );
        }
        if !self.workspace.settings.allows_registration(&email)
            || !self.collab.invite_valid(&input.invite_token, &email)
        {
            return v2_error(
                403,
                CODE_UNAUTHORIZED,
                "a valid invitation token is required",
                request_id,
                None,
            );
        }
        let password_hash = match AuthService::hash_password(&input.password) {
            Ok(hash) => hash,
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error, request_id, None);
            }
        };
        let previous_member_id = orphan_account.map(|account| account.member_id.clone());
        let account = match orphan_account {
            Some(account) => Account {
                id: account.id.clone(),
                member_id: member.id.clone(),
                email: email.clone(),
                password_hash,
                created_at: now_iso(),
            },
            None => Account {
                id: format!("account-{}", uuid::Uuid::new_v4()),
                member_id: member.id.clone(),
                email: email.clone(),
                password_hash,
                created_at: now_iso(),
            },
        };
        if let Some(previous_member_id) = previous_member_id {
            if let Err(error) = self.auth.upsert_account(&account) {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
            let mut collab = self.collab.clone();
            collab.consume_invite(&input.invite_token, &email);
            collab.membership_recoveries.retain(|record| {
                !matches!(
                    record,
                    MembershipRecovery::PendingSessionCleanup { member_id }
                        if member_id == &previous_member_id
                )
            });
            collab
                .membership_recoveries
                .push(MembershipRecovery::PendingSessionCleanup {
                    member_id: previous_member_id,
                });
            collab.version = collab.version.saturating_add(1);
            let event = self.access_changed_event("member registered");
            if let Err(error) = self.commit_collab_candidate(collab, event) {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
            if let Err(error) = self.reconcile_membership_recoveries() {
                tracing::warn!(%error, "membership session cleanup remains pending after registration");
            }
        } else {
            if let Err(error) = self.auth.upsert_account(&account) {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
            let mut collab = self.collab.clone();
            collab.consume_invite(&input.invite_token, &email);
            let event = self.access_changed_event("member registered");
            if let Err(error) = self.commit_collab_candidate(collab, event) {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        }
        self.queue_verification_email(&email);
        match self.issue_session(&member) {
            Ok(session) => json(200, Envelope::ok(session)),
            Err(error) => v2_error(500, CODE_INTERNAL, error, request_id, None),
        }
    }

    /// `POST /api/v2/auth/password`: change the caller's password, revoke every
    /// other session and return a fresh session (spec-152).
    pub(in crate::server) fn change_password(
        &mut self,
        request: &ApiRequest,
        connection: &Connection,
        request_id: &str,
    ) -> ApiResponse {
        let input = match parse_body::<ChangePasswordInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_INVALID_JSON, message, request_id, None);
            }
        };
        if let Err(message) = AuthService::validate_new_password(&input.new_password) {
            return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
        }
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id)
            .cloned()
        else {
            return v2_error(
                401,
                CODE_UNAUTHORIZED,
                "account has no workspace member",
                request_id,
                None,
            );
        };
        let mut account = match self.auth.find_account(&member.email) {
            Ok(Some(account)) => account,
            Ok(None) => {
                return v2_error(
                    401,
                    CODE_UNAUTHORIZED,
                    "this member has no password account",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        if !auth::verify_password(&account.password_hash, &input.current_password) {
            return v2_error(
                401,
                CODE_UNAUTHORIZED,
                "current password is incorrect",
                request_id,
                None,
            );
        }
        account.password_hash = match AuthService::hash_password(&input.new_password) {
            Ok(hash) => hash,
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error, request_id, None);
            }
        };
        if let Err(error) = self.auth.upsert_account(&account) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        if let Err(error) = self.revoke_member_sessions(&member.id) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        match self.issue_session(&member) {
            Ok(session) => json(200, Envelope::ok(session)),
            Err(error) => v2_error(500, CODE_INTERNAL, error, request_id, None),
        }
    }

    /// `POST /api/v2/auth/reset`: owner resets a member's password and revokes
    /// that member's sessions (spec-152).
    pub(in crate::server) fn reset_password(
        &mut self,
        request: &ApiRequest,
        connection: &Connection,
        request_id: &str,
    ) -> ApiResponse {
        if !self.is_owner(connection) {
            return v2_error(
                403,
                crate::server::contract::CODE_RESTRICTED_RESOURCE,
                "owner access is required to reset a password",
                request_id,
                None,
            );
        }
        let input = match parse_body::<ResetPasswordInput>(request) {
            Ok(input) => input,
            Err(message) => {
                return v2_error(400, CODE_INVALID_JSON, message, request_id, None);
            }
        };
        if let Err(message) = AuthService::validate_new_password(&input.new_password) {
            return v2_error(400, CODE_VALIDATION_ERROR, message, request_id, None);
        }
        let email = input.email.trim().to_lowercase();
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.email.eq_ignore_ascii_case(&email))
            .cloned()
        else {
            return v2_error(
                404,
                crate::server::contract::CODE_NOT_FOUND,
                "member not found",
                request_id,
                None,
            );
        };
        let mut account = match self.auth.find_account(&email) {
            Ok(Some(account)) => account,
            Ok(None) => {
                return v2_error(
                    404,
                    crate::server::contract::CODE_NOT_FOUND,
                    "account not found",
                    request_id,
                    None,
                );
            }
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
            }
        };
        account.password_hash = match AuthService::hash_password(&input.new_password) {
            Ok(hash) => hash,
            Err(error) => {
                return v2_error(500, CODE_INTERNAL, error, request_id, None);
            }
        };
        if let Err(error) = self.auth.upsert_account(&account) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        if let Err(error) = self.revoke_member_sessions(&member.id) {
            return v2_error(500, CODE_INTERNAL, error.to_string(), request_id, None);
        }
        json(
            200,
            Envelope::ok(serde_json::json!({
                "status": "password_reset",
                "member_id": member.id,
            })),
        )
    }

    /// Create, list and revoke scoped integration tokens. Token management is
    /// only available to interactive sessions/local owner, never to another
    /// integration token.
    pub(in crate::server) fn handle_api_tokens(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path != "/api/v2/auth/tokens" && !path.starts_with("/api/v2/auth/tokens/") {
            return Ok(None);
        }
        if connection.kind == ConnectionKind::Api {
            return fail(v2_error(
                403,
                CODE_RESTRICTED_RESOURCE,
                "integration tokens cannot manage integration tokens",
                request_id,
                None,
            ));
        }
        if path == "/api/v2/auth/tokens" && request.method == Method::Get {
            let tokens = match self.auth.list_api_tokens(&connection.member_id) {
                Ok(tokens) => tokens,
                Err(error) => {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
            };
            let infos: Vec<_> = tokens.iter().map(ApiToken::info).collect();
            return ok(json(200, Envelope::ok(infos)));
        }
        if path == "/api/v2/auth/tokens" && request.method == Method::Post {
            let input = match parse_body::<ApiTokenInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            let name = input.name.trim().to_string();
            if name.is_empty() || name.chars().count() > 120 {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "token name must be between 1 and 120 characters",
                    request_id,
                    None,
                ));
            }
            if input.scopes.is_empty() {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "at least one scope is required",
                    request_id,
                    None,
                ));
            }
            if let Some(days) = input.expires_in_days
                && !(1..=3650).contains(&days)
            {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "expires_in_days must be between 1 and 3650",
                    request_id,
                    None,
                ));
            }
            let mut scopes = Vec::new();
            for scope in input.scopes {
                let scope = scope.trim().to_string();
                if !auth::api_token_scope_valid(&scope) {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        format!("unsupported scope `{scope}`"),
                        request_id,
                        None,
                    ));
                }
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
            }
            let raw = auth::new_api_token();
            let created_at = now_iso();
            let expires_at = input.expires_in_days.map(auth::api_token_expiry);
            let token = ApiToken {
                id: format!("tok-{}", uuid::Uuid::new_v4()),
                member_id: connection.member_id.clone(),
                name,
                token_hash: auth::hash_token(&raw),
                scopes: scopes.clone(),
                created_at: created_at.clone(),
                expires_at: expires_at.clone(),
            };
            if let Err(error) = self.auth.save_api_token(&token) {
                return fail(v2_error(
                    500,
                    CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            return ok(json(
                201,
                Envelope::ok(ApiTokenCreated {
                    token: raw,
                    id: token.id,
                    name: token.name,
                    scopes,
                    created_at,
                    expires_at,
                }),
            ));
        }
        if let Some(token_id) = path.strip_prefix("/api/v2/auth/tokens/")
            && !token_id.is_empty()
            && !token_id.contains('/')
            && request.method == Method::Delete
        {
            match self.auth.delete_api_token(&connection.member_id, token_id) {
                Ok(true) => return ok(json(200, Envelope::ok("revoked".to_string()))),
                Ok(false) => {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "integration token not found",
                        request_id,
                        None,
                    ));
                }
                Err(error) => {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
            }
        }
        Ok(None)
    }

    /// Session routes that need an already-resolved connection.
    pub(in crate::server) fn handle_v2_auth(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path == "/api/v2/auth/tokens" || path.starts_with("/api/v2/auth/tokens/") {
            return self.handle_api_tokens(request, path, request_id, connection);
        }
        if path == "/api/v2/auth/push" {
            return ok(self.handle_browser_push(request, connection, request_id));
        }
        if path == "/api/v2/auth/account/email-test" && request.method == Method::Post {
            return ok(self.queue_test_email(request, connection, request_id));
        }
        if path == "/api/v2/auth/account" || path == "/api/v2/auth/account/sessions" {
            return ok(self.handle_account(request, path, request_id, connection));
        }
        if path == "/api/v2/auth/password" && request.method == Method::Post {
            return ok(self.change_password(request, connection, request_id));
        }
        if path == "/api/v2/auth/reset" && request.method == Method::Post {
            return ok(self.reset_password(request, connection, request_id));
        }
        if path == "/api/v2/auth/logout" && request.method == Method::Post {
            if let Err(error) = self.auth.logout_token(&connection.token) {
                return fail(v2_error(
                    500,
                    CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            // The demo owner token is not a persisted session; keep it usable.
            if connection.kind == crate::server::contract::ConnectionKind::Session {
                self.invalidate_session(&connection.token);
                self.runtime
                    .connections
                    .retain(|existing| existing.token != connection.token);
            }
            return ok(json(200, Envelope::ok("logged_out".to_string())));
        }
        if path == "/api/v2/auth/session" && request.method == Method::Get {
            let token_hash = auth::hash_token(&connection.token);
            let session = match self.auth.find_session(&token_hash) {
                Ok(Some(session)) => session,
                Ok(None) => {
                    return fail(v2_error(
                        401,
                        CODE_UNAUTHORIZED,
                        "session not found",
                        request_id,
                        None,
                    ));
                }
                Err(error) => {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
            };
            if auth::session_is_expired(&session) {
                if let Err(error) = self.auth.delete_session(&token_hash) {
                    tracing::warn!(kind = ?error.kind(), "could not remove the expired session");
                }
                return fail(v2_error(
                    401,
                    CODE_UNAUTHORIZED,
                    "session expired",
                    request_id,
                    None,
                ));
            }
            let Some(member) = self
                .collab
                .members
                .iter()
                .find(|member| member.id == session.member_id)
            else {
                return fail(v2_error(
                    401,
                    CODE_UNAUTHORIZED,
                    "session member not found",
                    request_id,
                    None,
                ));
            };
            return ok(json(
                200,
                Envelope::ok(SessionInfo {
                    member_id: member.id.clone(),
                    email: member.email.clone(),
                    name: member.name.clone(),
                    expires_at: session.expires_at,
                }),
            ));
        }
        Ok(None)
    }
}
