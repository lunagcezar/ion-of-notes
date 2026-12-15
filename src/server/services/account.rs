//! Personal profile, account deletion and session management.

use crate::auth::{self, AccountDevice, AccountProfile};
use crate::collab::Role;
use crate::server::contract::{
    CODE_CONFLICT, CODE_INTERNAL, CODE_UNAUTHORIZED, CODE_VALIDATION_ERROR, ConnectionKind,
};
use crate::server::response::{json, v2_error};
use crate::server::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use serde::Deserialize;

#[derive(Deserialize)]
struct AccountInput {
    name: Option<String>,
    email: Option<String>,
    session_id: Option<String>,
    email_notifications: Option<bool>,
    weekly_digest: Option<bool>,
    page_update_digest: Option<bool>,
    page_follow: Option<PageFollowInput>,
    avatar: Option<String>,
}

#[derive(Deserialize)]
struct PageFollowInput {
    page_id: String,
    enabled: bool,
}

impl WorkspaceServer {
    pub(in crate::server) fn handle_account(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
        connection: &Connection,
    ) -> ApiResponse {
        let error =
            |status, code, message: String| v2_error(status, code, message, request_id, None);
        let internal = |err: std::io::Error| error(500, CODE_INTERNAL, err.to_string());
        let invalid = |message: &str| error(400, CODE_VALIDATION_ERROR, message.into());
        let signed_in = connection.kind == ConnectionKind::Session;
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id)
            .cloned()
        else {
            return error(401, CODE_UNAUTHORIZED, "Workspace member not found.".into());
        };
        if !signed_in && self.requires_auth() {
            return error(
                401,
                CODE_UNAUTHORIZED,
                "Sign in to manage your account.".into(),
            );
        }
        let current_hash = auth::hash_token(&connection.token);
        let sessions = || {
            if !signed_in {
                return Ok(Vec::new());
            }
            self.persistence
                .auth_store
                .member_sessions(&member.id)
                .map(|mut sessions| {
                    sessions.retain(|session| !auth::session_is_expired(session));
                    sessions.sort_by(|left, right| right.created_at.cmp(&left.created_at));
                    sessions
                })
        };

        if request.method == Method::Get {
            let sessions = match sessions() {
                Ok(sessions) => sessions,
                Err(err) => return internal(err),
            };
            return json(
                200,
                Envelope::ok(AccountProfile {
                    avatar: self.collab.profile_avatars.get(&member.id).cloned(),
                    email_notifications: signed_in
                        && self.collab.email_notification_members.contains(&member.id),
                    email_delivery_available: signed_in && self.notification_emails.is_some(),
                    email_test: signed_in
                        .then(|| self.email_tests.get(&member.id))
                        .flatten()
                        .map(|test| test.status()),
                    weekly_digest: signed_in && self.collab.weekly_digests.contains_key(&member.id),
                    page_update_digest: signed_in
                        && self.collab.page_update_digests.contains_key(&member.id),
                    followed_pages: if signed_in {
                        self.collab
                            .page_follows
                            .get(&member.id)
                            .into_iter()
                            .flatten()
                            .filter(|id| self.can_read_page(connection, id))
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    },
                    user_id: member.id,
                    name: member.name,
                    email: if signed_in {
                        member.email
                    } else {
                        String::new()
                    },
                    can_delete: signed_in && member.role != Role::Owner,
                    sessions: sessions
                        .into_iter()
                        .map(|session| AccountDevice {
                            id: auth::hash_token(&session.token_hash),
                            signed_in_at: session.created_at,
                            current: session.token_hash == current_hash,
                        })
                        .collect(),
                }),
            );
        }
        let input = match super::super::response::parse_body::<AccountInput>(request) {
            Ok(input) => input,
            Err(message) => return invalid(&message),
        };

        if request.method == Method::Patch {
            let name = input.name.as_deref().map(str::trim);
            if name.is_some_and(|name| {
                name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control)
            }) {
                return invalid("Enter a name between 1 and 100 characters.");
            }
            if name.is_none()
                && input.email_notifications.is_none()
                && input.weekly_digest.is_none()
                && input.page_update_digest.is_none()
                && input.page_follow.is_none()
                && input.avatar.is_none()
            {
                return invalid("Supply a profile or email notification preference.");
            }
            if (input.email_notifications.is_some()
                || input.weekly_digest.is_some()
                || input.page_update_digest.is_some()
                || input.page_follow.is_some())
                && !signed_in
            {
                return error(
                    401,
                    CODE_UNAUTHORIZED,
                    "Sign in to manage email notifications.".into(),
                );
            }
            if (input.email_notifications == Some(true)
                || input.weekly_digest == Some(true)
                || input.page_update_digest == Some(true))
                && self.notification_emails.is_none()
            {
                return error(
                    409,
                    CODE_CONFLICT,
                    "This server has no email provider configured.".into(),
                );
            }
            let mut collab = self.collab.clone();
            if let Some(follow) = input.page_follow {
                let pages = collab.page_follows.entry(member.id.clone()).or_default();
                if follow.enabled {
                    if !self.can_read_page(connection, &follow.page_id) {
                        return error(
                            403,
                            CODE_UNAUTHORIZED,
                            "You cannot follow this page.".into(),
                        );
                    }
                    if pages.len() >= 500 && !pages.contains(&follow.page_id) {
                        return invalid("You can follow up to 500 pages.");
                    }
                    pages.insert(follow.page_id);
                } else {
                    pages.remove(&follow.page_id);
                }
                if pages.is_empty() {
                    collab.page_follows.remove(&member.id);
                }
            }
            if let Some(avatar) = input.avatar {
                if avatar.is_empty() {
                    collab.profile_avatars.remove(&member.id);
                } else {
                    let avatar = match crate::model::ProfileAvatar::try_from(avatar) {
                        Ok(avatar) => avatar,
                        Err(message) => return invalid(message),
                    };
                    collab.profile_avatars.insert(member.id.clone(), avatar);
                }
            }
            if let Some(name) = name
                && let Some(profile) = collab.members.iter_mut().find(|item| item.id == member.id)
            {
                profile.set_preferred_name(name);
            }
            match input.email_notifications {
                Some(true) => {
                    collab.email_notification_members.insert(member.id.clone());
                }
                Some(false) => {
                    collab.email_notification_members.remove(&member.id);
                }
                None => {}
            }
            match input.weekly_digest {
                Some(true) => {
                    collab
                        .weekly_digests
                        .entry(member.id.clone())
                        .or_insert_with(|| crate::collab::DigestSchedule::new(chrono::Utc::now()));
                }
                Some(false) => {
                    collab.weekly_digests.remove(&member.id);
                }
                None => {}
            }
            match input.page_update_digest {
                Some(true) => {
                    collab
                        .page_update_digests
                        .entry(member.id.clone())
                        .or_insert_with(|| crate::collab::DigestSchedule::new(chrono::Utc::now()));
                }
                Some(false) => {
                    collab.page_update_digests.remove(&member.id);
                }
                None => {}
            }
            collab.version = collab.version.saturating_add(1);
            self.flush_persistence();
            if let Err(err) = self.persistence.collab_store.persist(&collab) {
                return internal(err);
            }
            self.collab = collab;
            return json(200, Envelope::ok("profile_saved"));
        }
        if !signed_in {
            return error(
                401,
                CODE_UNAUTHORIZED,
                "Sign in to manage your sessions.".into(),
            );
        }
        if path.ends_with("/sessions") {
            let sessions = match sessions() {
                Ok(sessions) => sessions,
                Err(err) => return internal(err),
            };
            for session in sessions.into_iter().filter(|session| {
                session.token_hash != current_hash
                    && input
                        .session_id
                        .as_ref()
                        .is_none_or(|id| *id == auth::hash_token(&session.token_hash))
            }) {
                if let Err(err) = self
                    .persistence
                    .auth_store
                    .delete_session(&session.token_hash)
                {
                    return internal(err);
                }
            }
        } else {
            if !input
                .email
                .as_deref()
                .is_some_and(|email| email.trim().eq_ignore_ascii_case(&member.email))
            {
                return invalid("Enter the email address of the signed-in account.");
            }
            if member.role == Role::Owner {
                return error(
                    409,
                    CODE_CONFLICT,
                    "The workspace owner account is required to administer this server.".into(),
                );
            }
            let mut collab = self.collab.clone();
            collab.members.retain(|item| item.id != member.id);
            collab.email_notification_members.remove(&member.id);
            collab.weekly_digests.remove(&member.id);
            collab.page_update_digests.remove(&member.id);
            collab.page_follows.remove(&member.id);
            collab.profile_avatars.remove(&member.id);
            collab
                .browser_subscriptions
                .retain(|_, subscription| subscription.member != member.id);
            let shared_name = collab
                .members
                .iter()
                .any(|item| item.share_name() == member.share_name());
            collab.shares.retain(|share| {
                share.subject != member.id
                    && !share.subject.eq_ignore_ascii_case(&member.email)
                    && (shared_name || share.subject != member.share_name())
            });
            collab
                .invites
                .retain(|invite| invite.member_id != member.id);
            collab.version = collab.version.saturating_add(1);
            if let Err(err) = self
                .persistence
                .auth_store
                .delete_account(&member.id, &collab)
            {
                return internal(err);
            }
            self.collab = collab;
            self.email_tests.remove(&member.id);
        }
        self.clear_session_caches();
        json(200, Envelope::ok("account_settings_saved"))
    }
}
