//! Comment write path: optimistic local state, the remote worker and the
//! comment-specific API (spec-182).
//!
//! Comment state lives outside the page tree, so it is persisted through
//! `PATCH /api/v2/comments/{id}/state` rather than a full workspace replace.
//! Every helper here keeps `last_committed.comments` in step so the debounced
//! workspace diff cannot race the comment request.

use crate::client::CommentOperationError;
use crate::model::{
    CommentDisplayNameDto, CommentDto, CommentInput, CommentReactionToggle, CommentStateInput,
    RichText, UserRef, now_iso,
};
use crate::ui::comment_submissions::CommentSubmissionRegistryStats;
use crate::ui::remote_worker::{RemoteCommand, RemoteResult};
use uuid::Uuid;

use super::super::app::IonOfNotesApp;

/// One boolean flag on a comment that can be toggled from the row menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommentFlag {
    Resolved,
    Read,
    Muted,
}

impl IonOfNotesApp {
    /// Apply and persist one state-only comment change.
    pub(super) fn update_comment_state(&mut self, id: &str, input: CommentStateInput) {
        if input.is_empty() {
            return;
        }
        let previous = self
            .workspace
            .comments
            .iter()
            .find(|comment| comment.id == id)
            .cloned();
        self.apply_comment_state_local(id, &input);
        self.comments.borrow_mut().invalidate();
        let Some(previous) = previous else {
            // Legacy page comments persist through the page PATCH.
            return;
        };
        self.sync_committed_comments();
        if self.remote.worker.is_some() {
            let queued = self.remote.worker.as_ref().is_some_and(|worker| {
                worker.send(RemoteCommand::UpdateCommentState {
                    id: id.to_string(),
                    input: input.clone(),
                    previous: Some(previous.clone()),
                })
            });
            if !queued {
                self.restore_comment(previous);
                self.page_status = Some("The comment could not be queued for the server.".into());
            }
            return;
        }
        match self
            .session
            .client_mut()
            .update_comment_state_v2(id, &input)
        {
            Ok(comment) => {
                self.replace_comment(comment);
                self.apply_confirmed_local_revision();
            }
            Err(error) => {
                self.restore_comment(previous);
                self.page_status = Some(error.to_string());
            }
        }
    }

    /// Toggle resolve, read or mute and persist the new value.
    pub(super) fn toggle_comment_flag(&mut self, id: &str, flag: CommentFlag) {
        let Some(value) = self.comment_flag_value(id, flag) else {
            return;
        };
        let mut input = CommentStateInput::default();
        match flag {
            CommentFlag::Resolved => input.resolved = Some(!value),
            CommentFlag::Read => input.read = Some(!value),
            CommentFlag::Muted => input.muted = Some(!value),
        }
        self.update_comment_state(id, input);
    }

    /// Toggle the current member's single reaction on a comment.
    pub(super) fn toggle_comment_reaction(&mut self, id: &str, emoji: &str) {
        self.update_comment_state(
            id,
            CommentStateInput {
                reaction: Some(CommentReactionToggle {
                    emoji: emoji.to_string(),
                }),
                ..CommentStateInput::default()
            },
        );
    }

    /// Persist an edited comment body.
    pub(super) fn edit_comment(&mut self, id: &str, text: String) {
        self.update_comment_state(
            id,
            CommentStateInput {
                rich_text: Some(vec![RichText::text(text)]),
                ..CommentStateInput::default()
            },
        );
    }

    /// Create a comment. Both transports own a durable `CommentSubmission`
    /// keyed by the user's intent so a lost response or rebuilt transport
    /// resumes the same upload/comment operation (spec 0759). The registry is
    /// session-scoped, bounded and evicts only settled entries (spec 0766).
    pub fn submit_comment(
        &mut self,
        input: CommentInput,
        attachment_path: Option<String>,
        page_id: &str,
    ) -> bool {
        let scope = self.comment_submission_scope();
        self.comment_submissions.switch_scope(&scope);
        let operation_key =
            self.comment_submissions
                .key_for(page_id, &input, attachment_path.as_deref());
        let mut submission = match self.comment_submissions.begin(
            operation_key.clone(),
            input,
            attachment_path,
            std::time::Instant::now(),
        ) {
            Ok(submission) => submission,
            Err(error) => {
                self.page_status = Some(error.to_string());
                return false;
            }
        };
        if self.remote.worker.is_some() {
            let temp_id = format!("pending-{}", Uuid::new_v4());
            let pending = self.pending_comment(
                &temp_id,
                &submission.input,
                submission.attachment_path.is_some(),
            );
            self.workspace.comments.push(pending);
            self.sync_committed_comments();
            self.comments.borrow_mut().invalidate();
            let sent = self.remote.worker.as_ref().is_some_and(|worker| {
                worker.send(RemoteCommand::CreateComment {
                    temp_id: temp_id.clone(),
                    operation_key: operation_key.clone(),
                    submission: Box::new(submission.clone()),
                })
            });
            if sent {
                return true;
            }
            self.comment_submissions
                .store_settled_failure(operation_key, submission);
            self.workspace
                .comments
                .retain(|comment| comment.id != temp_id);
            self.sync_committed_comments();
            self.comments.borrow_mut().invalidate();
            self.page_status = Some("The comment could not be queued for the server.".into());
            return false;
        }

        match self
            .session
            .client_mut()
            .submit_comment_submission(&mut submission)
        {
            Ok((comment, upload)) => {
                if let Some(upload) = upload {
                    self.remember_upload(upload);
                }
                self.insert_comment(comment);
                self.apply_confirmed_local_revision();
                self.comment_submissions.complete(&operation_key);
                true
            }
            Err(error) => {
                let error = CommentOperationError::classify(&error);
                self.handle_comment_submission_failure(operation_key, submission, &error);
                self.inline_comment_status = Some(error.to_string());
                false
            }
        }
    }

    pub(super) fn comment_submission_scope(&self) -> String {
        let transport = match self.session.client().api() {
            crate::app::DesktopApi::Local(_) => "local".to_string(),
            crate::app::DesktopApi::Remote(remote) => {
                format!("remote:{}", remote.base_url())
            }
        };
        format!(
            "{}|{}|{}",
            self.workspace.settings.id,
            self.current_member_id(),
            transport
        )
    }

    /// Configure the bounded submission registry (used by deterministic tests).
    pub fn configure_comment_submissions(
        &mut self,
        max_entries: usize,
        max_bytes: usize,
        retention: std::time::Duration,
    ) {
        self.comment_submissions
            .configure(max_entries, max_bytes, retention);
    }

    pub fn comment_submission_stats(&mut self) -> CommentSubmissionRegistryStats {
        self.comment_submissions.stats(std::time::Instant::now())
    }

    /// Explicitly cancel one retained comment intent.
    pub fn cancel_comment_submission(
        &mut self,
        page_id: &str,
        input: &CommentInput,
        attachment_path: Option<&str>,
    ) -> bool {
        let scope = self.comment_submission_scope();
        self.comment_submissions.switch_scope(&scope);
        let key = self
            .comment_submissions
            .key_for(page_id, input, attachment_path);
        self.cancel_comment_submission_operation(&key)
    }

    fn cancel_comment_submission_operation(&mut self, operation_key: &str) -> bool {
        self.comment_submissions.complete(operation_key)
    }

    /// Classify a failed comment attempt by stage: permanent/local pre-request
    /// rejections remove a fresh intent, retryable failures retain outcome
    /// unknown, and a local rejection after an earlier uncertain attempt keeps
    /// that uncertainty protected (specs 0782 and 0803).
    fn handle_comment_submission_failure(
        &mut self,
        operation_key: String,
        submission: crate::client::CommentSubmission,
        error: &CommentOperationError,
    ) {
        if error.is_permanent() {
            self.cancel_comment_submission_operation(&operation_key);
            return;
        }
        if error.is_local_rejection() {
            let previously_uncertain = self.comment_submissions.lifecycle(&operation_key)
                == Some(crate::ui::comment_submissions::CommentSubmissionLifecycle::OutcomeUnknown);
            if previously_uncertain {
                self.comment_submissions
                    .store_settled_failure(operation_key, submission);
            } else {
                self.cancel_comment_submission_operation(&operation_key);
            }
            return;
        }
        self.comment_submissions
            .store_failure(operation_key, submission);
    }

    fn remember_upload(&mut self, upload: crate::model::FileUpload) {
        if !self
            .workspace
            .file_uploads
            .iter()
            .any(|existing| existing.id == upload.id)
        {
            self.workspace.file_uploads.push(upload.clone());
        }
        if !self
            .last_committed
            .file_uploads
            .iter()
            .any(|existing| existing.id == upload.id)
        {
            self.last_committed.file_uploads.push(upload);
        }
    }

    /// Remove a comment locally and on the server.
    pub(super) fn delete_comment(&mut self, id: &str) {
        if let Some(previous) = self
            .workspace
            .comments
            .iter()
            .find(|comment| comment.id == id)
            .cloned()
        {
            self.workspace.comments.retain(|comment| comment.id != id);
            self.sync_committed_comments();
            self.comments.borrow_mut().invalidate();
            if self.remote.worker.is_some() {
                let sent = self.remote.worker.as_ref().is_some_and(|worker| {
                    worker.send(RemoteCommand::DeleteComment {
                        id: id.to_string(),
                        previous: previous.clone(),
                    })
                });
                if !sent {
                    self.restore_comment(previous);
                    self.page_status =
                        Some("The comment could not be queued for the server.".into());
                }
                return;
            }
            match self.session.client_mut().delete_comment_v2(id) {
                Ok(_) => {
                    self.apply_confirmed_local_revision();
                    self.page_status = Some(crate::i18n::t("comment_deleted"));
                }
                Err(error) => {
                    self.restore_comment(previous);
                    self.page_status = Some(error.to_string());
                }
            }
            return;
        }
        if let Some(page) = self.workspace.page_mut(&self.current_page) {
            page.comments.retain(|comment| comment.id != id);
        }
    }

    /// Replace a temporary or stale DTO with the server row.
    pub(super) fn replace_comment(&mut self, comment: CommentDto) {
        if let Some(slot) = self
            .workspace
            .comments
            .iter_mut()
            .find(|existing| existing.id == comment.id)
        {
            *slot = comment;
        } else {
            self.workspace.comments.push(comment);
        }
        self.sync_committed_comments();
        self.comments.borrow_mut().invalidate();
    }

    /// Insert a new comment returned by the server.
    pub(super) fn insert_comment(&mut self, comment: CommentDto) {
        self.workspace.comments.push(comment);
        self.sync_committed_comments();
        self.comments.borrow_mut().invalidate();
    }

    /// Restore a comment after a failed update or delete.
    pub(super) fn restore_comment(&mut self, comment: CommentDto) {
        if let Some(slot) = self
            .workspace
            .comments
            .iter_mut()
            .find(|existing| existing.id == comment.id)
        {
            *slot = comment;
        } else {
            self.workspace.comments.push(comment);
        }
        self.sync_committed_comments();
        self.comments.borrow_mut().invalidate();
    }

    /// Remove a temporary comment when its create request failed.
    pub(super) fn remove_pending_comment(&mut self, temp_id: &str) {
        self.workspace
            .comments
            .retain(|comment| comment.id != temp_id);
        self.sync_committed_comments();
        self.comments.borrow_mut().invalidate();
    }

    /// Apply a worker result that targets the comment collection.
    pub(super) fn apply_comment_result(&mut self, result: RemoteResult) {
        match result {
            RemoteResult::CommentCreated {
                temp_id,
                operation_key,
                submission,
                result,
            } => match result {
                Ok((comment, upload)) => {
                    self.comment_submissions.complete(&operation_key);
                    self.remove_pending_comment(&temp_id);
                    if let Some(upload) = upload {
                        self.remember_upload(upload);
                    }
                    self.insert_comment(comment);
                    self.inline_comment_status = Some(crate::i18n::t("comment_added"));
                    self.page_status = Some(crate::i18n::t("comment_added"));
                }
                Err(error) => {
                    let submission = *submission;
                    let text = submission
                        .input
                        .rich_text
                        .iter()
                        .map(RichText::plain_text)
                        .collect::<Vec<_>>()
                        .join("");
                    let attachment = submission
                        .attachment_path
                        .as_ref()
                        .map(|path| path.display().to_string());
                    match &submission.input.parent {
                        crate::model::ParentDto::Page { .. } => {
                            if self.comment_input.trim().is_empty() {
                                self.comment_input = text;
                            }
                            if let Some(attachment) = attachment
                                && self.inline_comment_attachment.trim().is_empty()
                            {
                                self.inline_comment_attachment = attachment;
                            }
                        }
                        crate::model::ParentDto::Block { .. } => {
                            if self.inline_comment_input.trim().is_empty() {
                                self.inline_comment_input = text;
                            }
                            if let Some(attachment) = attachment
                                && self.inline_comment_attachment.trim().is_empty()
                            {
                                self.inline_comment_attachment = attachment;
                            }
                        }
                        _ => {}
                    }
                    self.handle_comment_submission_failure(operation_key, submission, &error);
                    self.remove_pending_comment(&temp_id);
                    self.inline_comment_status = Some(error.message);
                }
            },
            RemoteResult::CommentStateChanged { previous, result } => match result {
                Ok(comment) => self.replace_comment(comment),
                Err(error) => {
                    if let Some(previous) = previous {
                        self.restore_comment(previous);
                    }
                    self.page_status = Some(error.message);
                }
            },
            RemoteResult::CommentDeleted { previous, result } => match result {
                Ok(_) => {
                    self.page_status = Some(crate::i18n::t("comment_deleted"));
                }
                Err(error) => {
                    self.restore_comment(previous);
                    self.page_status = Some(error.message);
                }
            },
            _ => {}
        }
    }

    fn sync_committed_comments(&mut self) {
        self.last_committed.comments = self.workspace.comments.clone();
    }

    fn comment_flag_value(&self, id: &str, flag: CommentFlag) -> Option<bool> {
        if let Some(comment) = self
            .workspace
            .comments
            .iter()
            .find(|comment| comment.id == id)
        {
            return Some(match flag {
                CommentFlag::Resolved => comment.resolved,
                CommentFlag::Read => comment.read,
                CommentFlag::Muted => comment.muted,
            });
        }
        self.workspace
            .page(&self.current_page)
            .and_then(|page| page.comments.iter().find(|comment| comment.id == id))
            .map(|comment| match flag {
                CommentFlag::Resolved => comment.resolved,
                CommentFlag::Read => comment.read,
                CommentFlag::Muted => comment.muted,
            })
    }

    fn apply_comment_state_local(&mut self, id: &str, input: &CommentStateInput) {
        let member = self.current_member_id();
        if let Some(comment) = self
            .workspace
            .comments
            .iter_mut()
            .find(|comment| comment.id == id)
        {
            apply_dto_state(comment, input, &member);
            return;
        }
        if let Some(page) = self.workspace.page_mut(&self.current_page)
            && let Some(comment) = page.comments.iter_mut().find(|comment| comment.id == id)
        {
            if let Some(resolved) = input.resolved {
                comment.resolved = resolved;
            }
            if let Some(read) = input.read {
                comment.read = read;
            }
            if let Some(muted) = input.muted {
                comment.muted = muted;
            }
            if let Some(toggle) = &input.reaction {
                crate::ui::comments::toggle_user_reaction(
                    &mut comment.reactions,
                    &toggle.emoji,
                    &member,
                );
            }
            if let Some(rich_text) = &input.rich_text {
                comment.text = rich_text
                    .iter()
                    .map(RichText::plain_text)
                    .collect::<Vec<_>>()
                    .join("");
            }
        }
    }

    fn pending_comment(
        &self,
        temp_id: &str,
        input: &CommentInput,
        has_attachment: bool,
    ) -> CommentDto {
        let member = self.current_member_id();
        let display = self
            .sharing
            .members
            .iter()
            .find(|candidate| candidate.id == member)
            .map(|candidate| CommentDisplayNameDto {
                r#type: "user".to_string(),
                resolved_name: candidate.name.clone(),
            });
        CommentDto {
            object: "comment".to_string(),
            id: temp_id.to_string(),
            parent: input.parent.clone(),
            discussion_id: input
                .discussion_id
                .clone()
                .unwrap_or_else(|| format!("discussion-{temp_id}")),
            property_id: input.property_id.clone(),
            anchor: input.anchor.clone(),
            created_time: now_iso(),
            last_edited_time: now_iso(),
            created_by: UserRef::new(member),
            rich_text: input.rich_text.clone(),
            attachments: Vec::new(),
            display_name: display,
            has_pending_attachments: has_attachment,
            resolved: false,
            read: false,
            muted: false,
            reactions: Vec::new(),
        }
    }
}

fn apply_dto_state(comment: &mut CommentDto, input: &CommentStateInput, member: &str) {
    if let Some(resolved) = input.resolved {
        comment.resolved = resolved;
    }
    if let Some(read) = input.read {
        comment.read = read;
    }
    if let Some(muted) = input.muted {
        comment.muted = muted;
    }
    if let Some(toggle) = &input.reaction {
        crate::ui::comments::toggle_user_reaction(&mut comment.reactions, &toggle.emoji, member);
    }
    if let Some(rich_text) = &input.rich_text {
        comment.rich_text = rich_text.clone();
        comment.last_edited_time = now_iso();
    }
}
