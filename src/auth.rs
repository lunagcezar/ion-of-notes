//! Accounts, password hashing and opaque sessions (spec-039).
//!
//! This module is transport-neutral. The `AuthStore` port is implemented by
//! the SQLite adapter and by an in-memory adapter for tests; password and token
//! helpers are pure functions.

use crate::lock::LockExt;
use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Development default used when `ION_OF_NOTES_OWNER_PASSWORD` is not set.
/// A production deployment must set the environment variable.
pub const DEFAULT_OWNER_PASSWORD: &str = "change-me-now";

/// Session lifetime in days.
pub const SESSION_DAYS: i64 = 30;

/// Read an owner password from a secret file (Docker/Kubernetes style).
///
/// Trailing CR/LF is removed; an empty file is rejected so a missing secret
/// cannot silently fall back to the development password.
pub fn read_password_file(path: &Path) -> io::Result<String> {
    let value = std::fs::read_to_string(path)?;
    let value = value.trim_end_matches(['\r', '\n']).to_string();
    if value.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "owner password file is empty",
        ));
    }
    Ok(value)
}

/// Resolve the owner password from an explicit value.
///
/// Production server mode must fail closed: `None` is only accepted when
/// `allow_default` is explicitly set for development.
pub fn require_owner_password(value: Option<String>, allow_default: bool) -> io::Result<String> {
    if let Some(value) = value {
        if value.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "owner password must not be empty",
            ));
        }
        return Ok(value);
    }
    if allow_default {
        return default_owner_password().map(str::to_string).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the development default password is disabled in release builds; set ION_OF_NOTES_OWNER_PASSWORD or ION_OF_NOTES_OWNER_PASSWORD_FILE",
            )
        });
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "set ION_OF_NOTES_OWNER_PASSWORD or ION_OF_NOTES_OWNER_PASSWORD_FILE (or ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD=1 for development)",
    ))
}

/// The development default exists only in debug builds. A release binary must
/// always receive an explicit owner password.
pub fn default_owner_password() -> Option<&'static str> {
    #[cfg(debug_assertions)]
    {
        Some(DEFAULT_OWNER_PASSWORD)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// One local account. The password is an Argon2id PHC string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub member_id: String,
    pub email: String,
    pub password_hash: String,
    pub created_at: String,
}

/// One opaque session. Only the SHA-256 token hash is persisted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub token_hash: String,
    pub member_id: String,
    pub created_at: String,
    pub expires_at: String,
}

/// Why a single-use email token was issued (spec-348).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailTokenPurpose {
    VerifyEmail,
    ResetPassword,
}

impl EmailTokenPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VerifyEmail => "verify_email",
            Self::ResetPassword => "reset_password",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "verify_email" => Some(Self::VerifyEmail),
            "reset_password" => Some(Self::ResetPassword),
            _ => None,
        }
    }
}

/// A single-use email token record. Only the token hash is persisted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailToken {
    pub token_hash: String,
    pub email: String,
    pub purpose: EmailTokenPurpose,
    pub created_at: String,
    pub expires_at: String,
    pub consumed_at: Option<String>,
}

/// `POST /api/v2/auth/login` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
}

/// Login response. The raw token is returned exactly once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResponse {
    pub token: String,
    pub expires_at: String,
    pub member_id: String,
    pub email: String,
    pub name: String,
}

/// `GET /api/v2/auth/session` response (no raw token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub member_id: String,
    pub email: String,
    pub name: String,
    pub expires_at: String,
}

/// Public details about a signed-in account and its active sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub user_id: String,
    pub name: String,
    pub email: String,
    pub can_delete: bool,
    #[serde(default)]
    pub avatar: Option<crate::model::ProfileAvatar>,
    #[serde(default)]
    pub email_notifications: bool,
    #[serde(default)]
    pub weekly_digest: bool,
    #[serde(default)]
    pub page_update_digest: bool,
    #[serde(default)]
    pub followed_pages: Vec<String>,
    #[serde(default)]
    pub email_delivery_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_test: Option<EmailTestStatus>,
    #[serde(default)]
    pub email_verified: bool,
    pub sessions: Vec<AccountDevice>,
}

/// The last test message's progress through the notification worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailTestStatus {
    Queued,
    Accepted,
    Rejected,
    Unconfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDevice {
    pub id: String,
    pub signed_in_at: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BrowserSubscription {
    pub member: String,
    pub session: String,
    pub subscription: webpush::Subscription,
}

/// Scopes an integration token may request. Tokens never inherit a session's
/// implicit permissions and are intersected with the member's role.
pub const API_TOKEN_SCOPES: &[&str] = &[
    "content:read",
    "content:write",
    "comments:read",
    "comments:write",
    "users:read",
    "users:email",
];

/// Whether a requested integration-token scope is supported.
pub fn api_token_scope_valid(scope: &str) -> bool {
    API_TOKEN_SCOPES.contains(&scope)
}

/// One persisted scoped integration token. Only the token hash is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiToken {
    pub id: String,
    pub member_id: String,
    pub name: String,
    pub token_hash: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub created_at: String,
    #[serde(default)]
    pub expires_at: Option<String>,
}

/// `POST /api/v2/auth/tokens` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ApiTokenInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expires_in_days: Option<u32>,
}

/// Creation response: the raw token appears exactly once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiTokenCreated {
    pub token: String,
    pub id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub expires_at: Option<String>,
}

/// Safe token metadata returned by list operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiTokenInfo {
    pub id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub expires_at: Option<String>,
}

impl ApiToken {
    pub fn info(&self) -> ApiTokenInfo {
        ApiTokenInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            scopes: self.scopes.clone(),
            created_at: self.created_at.clone(),
            expires_at: self.expires_at.clone(),
        }
    }
}

/// Create a raw integration token (`ion_tok_<uuid>`).
pub fn new_api_token() -> String {
    format!("ion_tok_{}", uuid::Uuid::new_v4().simple())
}

/// Expiry timestamp for an integration token issued for `days`.
pub fn api_token_expiry(days: u32) -> String {
    crate::model::format_timestamp_rfc3339(
        jiff::Timestamp::now()
            + jiff::SignedDuration::from_hours(i64::from(days) * 24),
    )
}

/// Whether an integration token is expired at `now` (RFC 3339).
pub fn api_token_is_expired_at(token: &ApiToken, now: &str) -> bool {
    let Some(expires_at) = token.expires_at.as_deref() else {
        return false;
    };
    let expires = expires_at.parse::<jiff::Timestamp>();
    let now = now.parse::<jiff::Timestamp>();
    match (expires, now) {
        (Ok(expires), Ok(now)) => expires <= now,
        _ => true,
    }
}

/// Persistence port for accounts and sessions.
pub trait AuthStore: Send + Sync {
    fn find_account(&self, email: &str) -> io::Result<Option<Account>>;
    fn upsert_account(&self, account: &Account) -> io::Result<()>;
    fn save_session(&self, session: &Session) -> io::Result<()>;
    fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>>;
    fn delete_session(&self, token_hash: &str) -> io::Result<()>;
    /// Remove every session for one member (password change/reset).
    fn delete_member_sessions(&self, member_id: &str) -> io::Result<()>;
    fn prune_sessions(&self, now: &str) -> io::Result<()>;

    fn member_sessions(&self, _member_id: &str) -> io::Result<Vec<Session>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Remove the credentials and sessions for one member. Collaboration
    /// persistence belongs to the server/cluster transaction, not the auth
    /// adapter.
    fn delete_account(&self, _member_id: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Whether requests must present a persisted session token.
    ///
    /// The local `NoAuthStore` is the only adapter that returns `false`; every
    /// production-capable store defaults to requiring authentication.
    fn requires_auth(&self) -> bool {
        true
    }

    /// Persist a single-use email verification/reset token record.
    fn save_email_token(&self, _token: &EmailToken) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "email tokens are not supported by this auth store",
        ))
    }

    /// Atomically consume a valid unexpired token with the expected purpose.
    fn consume_email_token(
        &self,
        _token_hash: &str,
        _purpose: EmailTokenPurpose,
        _now: &str,
    ) -> io::Result<Option<EmailToken>> {
        Ok(None)
    }

    /// Remove expired or already consumed token records.
    fn prune_email_tokens(&self, _now: &str) -> io::Result<()> {
        Ok(())
    }

    /// Whether an account's email address has been verified.
    fn email_verified(&self, _email: &str) -> io::Result<bool> {
        Ok(false)
    }

    /// Mark an account's email address as verified.
    fn set_email_verified(&self, _email: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "email verification is not supported by this auth store",
        ))
    }

    /// Persist one scoped integration token (hash only).
    fn save_api_token(&self, _token: &ApiToken) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "integration tokens are not supported by this auth store",
        ))
    }

    /// Resolve an integration token by hash.
    fn find_api_token(&self, _token_hash: &str) -> io::Result<Option<ApiToken>> {
        Ok(None)
    }

    /// List a member's integration tokens (safe metadata).
    fn list_api_tokens(&self, _member_id: &str) -> io::Result<Vec<ApiToken>> {
        Ok(Vec::new())
    }

    /// Delete one token owned by `member_id`; returns whether it existed.
    fn delete_api_token(&self, _member_id: &str, _token_id: &str) -> io::Result<bool> {
        Ok(false)
    }

    /// Remove every integration token for one member.
    fn delete_member_api_tokens(&self, _member_id: &str) -> io::Result<()> {
        Ok(())
    }
}

/// Null adapter: the demo owner token remains the only credential.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAuthStore;

impl AuthStore for NoAuthStore {
    fn find_account(&self, _email: &str) -> io::Result<Option<Account>> {
        Ok(None)
    }

    fn upsert_account(&self, _account: &Account) -> io::Result<()> {
        Ok(())
    }

    fn save_session(&self, _session: &Session) -> io::Result<()> {
        Ok(())
    }

    fn find_session(&self, _token_hash: &str) -> io::Result<Option<Session>> {
        Ok(None)
    }

    fn delete_session(&self, _token_hash: &str) -> io::Result<()> {
        Ok(())
    }

    fn delete_member_sessions(&self, _member_id: &str) -> io::Result<()> {
        Ok(())
    }

    fn prune_sessions(&self, _now: &str) -> io::Result<()> {
        Ok(())
    }

    fn requires_auth(&self) -> bool {
        false
    }
}

/// In-memory adapter for tests and previews.
#[derive(Debug, Clone, Default)]
pub struct MemoryAuthStore {
    accounts: Arc<Mutex<Vec<Account>>>,
    sessions: Arc<Mutex<Vec<Session>>>,
    email_tokens: Arc<Mutex<Vec<EmailToken>>>,
    email_verified: Arc<Mutex<HashSet<String>>>,
    api_tokens: Arc<Mutex<Vec<ApiToken>>>,
}

impl AuthStore for MemoryAuthStore {
    fn member_sessions(&self, member_id: &str) -> io::Result<Vec<Session>> {
        Ok(self
            .sessions
            .lock_or_log()
            .iter()
            .filter(|session| session.member_id == member_id)
            .cloned()
            .collect())
    }

    fn delete_account(&self, member_id: &str) -> io::Result<()> {
        let mut accounts = self.accounts.lock_or_log();
        let mut sessions = self.sessions.lock_or_log();
        accounts.retain(|account| account.member_id != member_id);
        sessions.retain(|session| session.member_id != member_id);
        self.api_tokens
            .lock_or_log()
            .retain(|token| token.member_id != member_id);
        Ok(())
    }

    fn find_account(&self, email: &str) -> io::Result<Option<Account>> {
        Ok(self
            .accounts
            .lock_or_log()
            .iter()
            .find(|account| account.email.eq_ignore_ascii_case(email))
            .cloned())
    }

    fn upsert_account(&self, account: &Account) -> io::Result<()> {
        let mut accounts = self.accounts.lock_or_log();
        accounts.retain(|existing| {
            existing.id != account.id && !existing.email.eq_ignore_ascii_case(&account.email)
        });
        accounts.push(account.clone());
        Ok(())
    }

    fn save_session(&self, session: &Session) -> io::Result<()> {
        let mut sessions = self.sessions.lock_or_log();
        sessions.retain(|existing| existing.token_hash != session.token_hash);
        sessions.push(session.clone());
        Ok(())
    }

    fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        Ok(self
            .sessions
            .lock_or_log()
            .iter()
            .find(|session| session.token_hash == token_hash)
            .cloned())
    }

    fn delete_session(&self, token_hash: &str) -> io::Result<()> {
        self.sessions
            .lock_or_log()
            .retain(|session| session.token_hash != token_hash);
        Ok(())
    }

    fn delete_member_sessions(&self, member_id: &str) -> io::Result<()> {
        self.sessions
            .lock_or_log()
            .retain(|session| session.member_id != member_id);
        Ok(())
    }

    fn prune_sessions(&self, now: &str) -> io::Result<()> {
        self.sessions
            .lock_or_log()
            .retain(|session| !session_is_expired_at(session, now));
        Ok(())
    }

    fn save_email_token(&self, token: &EmailToken) -> io::Result<()> {
        let mut tokens = self.email_tokens.lock_or_log();
        tokens.retain(|existing| existing.token_hash != token.token_hash);
        tokens.push(token.clone());
        Ok(())
    }

    fn consume_email_token(
        &self,
        token_hash: &str,
        purpose: EmailTokenPurpose,
        now: &str,
    ) -> io::Result<Option<EmailToken>> {
        let mut tokens = self.email_tokens.lock_or_log();
        let Some(token) = tokens.iter_mut().find(|token| {
            token.token_hash == token_hash
                && token.purpose == purpose
                && token.consumed_at.is_none()
                && !email_token_is_expired_at(token, now)
        }) else {
            return Ok(None);
        };
        token.consumed_at = Some(now.to_string());
        Ok(Some(token.clone()))
    }

    fn prune_email_tokens(&self, now: &str) -> io::Result<()> {
        self.email_tokens
            .lock_or_log()
            .retain(|token| token.consumed_at.is_none() && !email_token_is_expired_at(token, now));
        Ok(())
    }

    fn email_verified(&self, email: &str) -> io::Result<bool> {
        Ok(self
            .email_verified
            .lock_or_log()
            .contains(&email.to_ascii_lowercase()))
    }

    fn set_email_verified(&self, email: &str) -> io::Result<()> {
        self.email_verified
            .lock_or_log()
            .insert(email.to_ascii_lowercase());
        Ok(())
    }

    fn save_api_token(&self, token: &ApiToken) -> io::Result<()> {
        let mut tokens = self.api_tokens.lock_or_log();
        tokens.retain(|existing| existing.id != token.id);
        tokens.push(token.clone());
        Ok(())
    }

    fn find_api_token(&self, token_hash: &str) -> io::Result<Option<ApiToken>> {
        Ok(self
            .api_tokens
            .lock_or_log()
            .iter()
            .find(|token| token.token_hash == token_hash)
            .cloned())
    }

    fn list_api_tokens(&self, member_id: &str) -> io::Result<Vec<ApiToken>> {
        Ok(self
            .api_tokens
            .lock_or_log()
            .iter()
            .filter(|token| token.member_id == member_id)
            .cloned()
            .collect())
    }

    fn delete_api_token(&self, member_id: &str, token_id: &str) -> io::Result<bool> {
        let mut tokens = self.api_tokens.lock_or_log();
        let before = tokens.len();
        tokens.retain(|token| !(token.member_id == member_id && token.id == token_id));
        Ok(tokens.len() != before)
    }

    fn delete_member_api_tokens(&self, member_id: &str) -> io::Result<()> {
        self.api_tokens
            .lock_or_log()
            .retain(|token| token.member_id != member_id);
        Ok(())
    }
}

/// Hash a password with Argon2id (PHC string, random salt).
pub fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| error.to_string())
}

/// Verify a password against an Argon2id PHC string.
pub fn verify_password(password_hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(password_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Create a new opaque session token (`sess_<uuid>`).
pub fn new_session_token() -> String {
    format!("sess_{}", uuid::Uuid::new_v4().simple())
}

/// Hash a session token for storage and lookup.
pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    to_hex(&hasher.finalize())
}

/// Expiry timestamp for a new session.
pub fn session_expiry() -> String {
    crate::model::format_timestamp_rfc3339(
        jiff::Timestamp::now() + jiff::SignedDuration::from_hours(SESSION_DAYS * 24),
    )
}

/// Create a new opaque email token (`et_<uuid>`).
pub fn new_email_token() -> String {
    format!("et_{}", uuid::Uuid::new_v4().simple())
}

/// Expiry timestamp for an email token issued for `minutes`.
pub fn email_token_expiry(minutes: i64) -> String {
    crate::model::format_timestamp_rfc3339(
        jiff::Timestamp::now() + jiff::SignedDuration::from_secs(minutes * 60),
    )
}

/// Whether an email token is expired at `now` (RFC 3339).
pub fn email_token_is_expired_at(token: &EmailToken, now: &str) -> bool {
    let expires = token.expires_at.parse::<jiff::Timestamp>();
    let now = now.parse::<jiff::Timestamp>();
    match (expires, now) {
        (Ok(expires), Ok(now)) => expires <= now,
        _ => true,
    }
}

/// Whether a session has expired relative to `now` (RFC 3339).
pub fn session_is_expired_at(session: &Session, now: &str) -> bool {
    let expires = session.expires_at.parse::<jiff::Timestamp>();
    let now = now.parse::<jiff::Timestamp>();
    match (expires, now) {
        (Ok(expires), Ok(now)) => expires <= now,
        _ => true,
    }
}

/// Whether a session has expired now.
pub fn session_is_expired(session: &Session) -> bool {
    session_is_expired_at(session, &crate::model::now_iso())
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // `write!` avoids one temporary String per byte.
        let _ = write!(output, "{byte:02x}");
    }
    output
}
