//! Workspace roster commands and their role boundaries.

use super::error::{HandlerError, HandlerResult};
use super::{Connection, WorkspaceServer};
use crate::collab::{
    CollabState, Member, MemberDraft, Role, WorkspaceInvitation, WorkspaceInvitationInput,
};

impl WorkspaceServer {
    fn roster_actor(&self, connection: &Connection) -> HandlerResult<Role> {
        self.collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id)
            .map(|member| member.role)
            .filter(|role| role.can_manage(Role::Guest))
            .ok_or_else(roster_forbidden)
    }

    fn roster_target(&self, actor: Role, member_id: &str) -> HandlerResult<&Member> {
        let member = self
            .collab
            .members
            .iter()
            .find(|member| member.id == member_id)
            .ok_or_else(|| HandlerError::not_found("Member not found."))?;
        if !actor.can_manage(member.role) {
            return Err(roster_forbidden());
        }
        Ok(member)
    }

    pub(super) fn invite_to_workspace(
        &mut self,
        connection: &Connection,
        input: WorkspaceInvitationInput,
    ) -> HandlerResult<WorkspaceInvitation> {
        let actor = self.roster_actor(connection)?;
        if !actor.can_manage(input.role) {
            return Err(roster_forbidden());
        }
        let email = input.email.trim().to_lowercase();
        let name = email
            .split_once('@')
            .filter(|(local, domain)| {
                !local.is_empty()
                    && domain.contains('.')
                    && !domain.starts_with('.')
                    && !domain.ends_with('.')
                    && !domain.contains('@')
            })
            .filter(|_| {
                email.len() <= 254 && !email.chars().any(|c| c.is_whitespace() || c.is_control())
            })
            .map(|(local, _)| local.to_owned())
            .ok_or_else(|| HandlerError::validation("Enter a valid email address."))?;
        let normalized_message = input
            .message
            .trim()
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        if normalized_message
            .chars()
            .any(|character| character.is_control() && character != '\n')
        {
            return Err(HandlerError::validation(
                "The invitation message contains unsupported control characters.",
            ));
        }
        let message = normalized_message.as_str();
        if message.chars().count() > 1000 {
            return Err(HandlerError::validation(
                "Keep the invitation message within 1000 characters.",
            ));
        }
        if self.requires_auth() && !self.workspace.settings.allows_registration(&email) {
            return Err(HandlerError::validation(
                "This address is outside the allowed email domains.",
            ));
        }

        let mut collab = self.collab.clone();
        let member = if let Some(member) = collab
            .members
            .iter_mut()
            .find(|member| member.email.eq_ignore_ascii_case(&email))
        {
            if !actor.can_manage(member.role) {
                return Err(roster_forbidden());
            }
            member.role = input.role;
            member.clone()
        } else {
            collab.invite(MemberDraft {
                name,
                email: email.clone(),
                role: input.role,
            })
        };
        let existing_account = if self.requires_auth() {
            self.auth.find_account(&email).map_err(storage_error)?
        } else {
            None
        };
        let orphan_account = existing_account.as_ref().filter(|account| {
            !collab
                .members
                .iter()
                .any(|member| member.id == account.member_id)
        });
        let (token, expires_at) = if self.requires_auth() && existing_account.is_none() {
            let (token, expires_at) = collab
                .create_invite(&member.id)
                .ok_or_else(|| HandlerError::internal("Could not create the invitation."))?;
            (Some(token), Some(expires_at))
        } else {
            (None, None)
        };
        let orphan_account = orphan_account.cloned();
        self.commit_roster(collab).map_err(storage_error)?;
        if let Some(mut account) = orphan_account {
            let previous_member_id = account.member_id.clone();
            account.member_id = member.id.clone();
            self.replace_orphan_account(&previous_member_id, &account)
                .map_err(storage_error)?;
        }
        let email_queued = token
            .as_ref()
            .is_some_and(|token| self.enqueue_invitation(&member, token, message));
        Ok(WorkspaceInvitation {
            member,
            token,
            expires_at,
            email_queued,
        })
    }

    pub(super) fn update_workspace_role(
        &mut self,
        connection: &Connection,
        id: &str,
        role: Role,
    ) -> HandlerResult<Member> {
        let actor = self.roster_actor(connection)?;
        if !actor.can_manage(role) {
            return Err(roster_forbidden());
        }
        let mut member = self.roster_target(actor, id)?.clone();
        if member.role != role {
            let mut collab = self.collab.clone();
            member.role = role;
            if let Some(entry) = collab.members.iter_mut().find(|entry| entry.id == id) {
                *entry = member.clone();
            }
            self.commit_roster(collab).map_err(storage_error)?;
        }
        Ok(member)
    }

    pub(super) fn remove_workspace_guest(
        &mut self,
        connection: &Connection,
        id: &str,
    ) -> HandlerResult<()> {
        let actor = self.roster_actor(connection)?;
        let member = self.roster_target(actor, id)?.clone();
        if member.role != Role::Guest {
            return Err(roster_forbidden());
        }
        self.remove_membership(&member).map_err(storage_error)
    }

    fn commit_roster(&mut self, mut collab: CollabState) -> std::io::Result<()> {
        collab.version = collab.version.saturating_add(1);
        let event = self.access_changed_event("workspace roster changed");
        self.commit_collab_candidate(collab, event)?;
        self.clear_session_caches();
        Ok(())
    }

    /// Reconcile an orphan auth account (whose member id is no longer in the
    /// roster) with a newly invited/registered member id, clearing old
    /// sessions (spec-454).
    pub(super) fn replace_orphan_account(
        &self,
        previous_member_id: &str,
        account: &crate::auth::Account,
    ) -> std::io::Result<()> {
        self.auth.upsert_account(account)?;
        if let Err(error) = self.auth.delete_member_sessions(previous_member_id) {
            tracing::warn!(%error, member_id = %previous_member_id, "could not clear orphan account sessions");
        }
        Ok(())
    }

    pub(super) fn remove_membership(&mut self, member: &Member) -> std::io::Result<()> {
        self.flush_persistence()?;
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
        let event = self.access_changed_event("workspace membership removed");
        self.commit_collab_candidate(collab, event)?;
        if self.requires_auth()
            && let Err(error) = self.auth.delete_account(&member.id)
        {
            tracing::warn!(%error, member_id = %member.id, "removed member auth cleanup failed");
            self.clear_session_caches();
            return Err(error);
        }
        self.cluster_publish(self.auth_changed_event(Some(&member.id)));
        self.runtime
            .connections
            .retain(|connection| connection.member_id != member.id);
        self.email_tests.remove(&member.id);
        self.clear_session_caches();
        Ok(())
    }
}

fn storage_error(error: std::io::Error) -> HandlerError {
    tracing::warn!(%error, "workspace roster storage failed");
    HandlerError::internal("Could not save the workspace roster.")
}

fn roster_forbidden() -> HandlerError {
    HandlerError::new(
        403,
        super::contract::CODE_RESTRICTED_RESOURCE,
        "You cannot manage this workspace role.",
    )
}
