//! Optional Resend delivery of account notifications and digests.

use crate::lock::LockExt;
use crate::model::{CommentDto, Mention, RichText};
use std::collections::HashSet;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::WorkspaceServer;

/// An opt-in notification for one workspace account.
pub struct NotificationEmail {
    pub recipient: String,
    pub idempotency_key: String,
    member_id: String,
    page_id: String,
}

impl WorkspaceServer {
    /// Use an out-of-band delivery queue so comment writes never wait on email.
    pub fn set_notification_email_queue(&mut self, sender: SyncSender<NotificationEmail>) {
        self.notification_emails = Some(sender);
    }

    pub(in crate::server) fn enqueue_comment_email(&self, page_id: &str, comment: &CommentDto) {
        let Some(sender) = &self.notification_emails else {
            return;
        };
        if self.collab.email_notification_members.is_empty() {
            return;
        }
        let recipients = self.comment_recipients(comment);

        for member in self.collab.members.iter().filter(|member| {
            recipients.contains(member.id.as_str())
                && self.collab.email_notification_members.contains(&member.id)
                && self.member_page_access(&member.id, page_id) != crate::collab::Access::None
        }) {
            if sender
                .try_send(NotificationEmail {
                    recipient: member.email.clone(),
                    member_id: member.id.clone(),
                    page_id: page_id.to_string(),
                    idempotency_key: crate::auth::hash_token(&format!(
                        "{}/{}",
                        comment.id, member.id
                    )),
                })
                .is_err()
            {
                tracing::warn!("comment email delivery queue unavailable");
                break;
            }
        }
    }

    pub(in crate::server) fn comment_recipients<'a>(
        &'a self,
        comment: &'a CommentDto,
    ) -> HashSet<&'a str> {
        let mut recipients: HashSet<&str> = comment
            .rich_text
            .iter()
            .filter_map(|span| match span {
                RichText::Mention {
                    mention: Mention::User { id },
                    ..
                } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        recipients.extend(
            self.workspace
                .comments
                .iter()
                .filter(|previous| {
                    previous.id != comment.id
                        && previous.discussion_id == comment.discussion_id
                        && previous.parent == comment.parent
                        && !previous.muted
                })
                .map(|previous| previous.created_by.id.as_str()),
        );

        recipients.remove(comment.created_by.id.as_str());
        recipients
    }
}

/// Enable server delivery when both sender settings are present.
pub(in crate::server) fn configure_resend(server: &Arc<Mutex<WorkspaceServer>>) {
    if !server.lock_or_log().requires_auth() {
        return;
    }
    let key = std::env::var("RESEND_API_KEY").ok().or_else(|| {
        let path = std::env::var_os("RESEND_API_KEY_FILE")?;
        match crate::auth::read_password_file(std::path::Path::new(&path)) {
            Ok(key) => Some(key),
            Err(_) => {
                tracing::warn!("could not read the configured email provider secret");
                None
            }
        }
    });
    let (Some(key), Ok(from)) = (key, std::env::var("ION_OF_NOTES_EMAIL_FROM")) else {
        return;
    };
    if key.trim().is_empty() || from.trim().is_empty() {
        return;
    }
    let (sender, receiver) = mpsc::sync_channel::<NotificationEmail>(64);
    let workspace = Arc::downgrade(server);
    let worker = std::thread::Builder::new().name("ion-email-notifications".into()).spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        let resend = Resend { agent, from, key };
        let mut check_at = std::time::Instant::now();
        loop {
            let Some(server) = workspace.upgrade() else {
                break;
            };
            if std::time::Instant::now() >= check_at {
                let delivery = server.lock_or_log().claim_weekly_digest(chrono::Utc::now());
                match delivery {
                    Ok(Some(delivery)) => {
                        let count = delivery.updated_pages;
                        let pages = if count == 1 { "page was" } else { "pages were" };
                        let message = format!(
                            "{count} {pages} updated by others this week. Open your workspace to see the activity."
                        );
                        let result = resend.send(
                            &delivery.recipient, &delivery.idempotency_key,
                            "Your weekly ion-of-notes digest", &message,
                        );
                        if result != DeliveryResult::Accepted {
                            tracing::warn!("weekly digest email could not be sent");
                        }
                        if result != DeliveryResult::Retry
                            && server.lock_or_log().complete_weekly_digest(&delivery).is_err()
                        {
                            tracing::warn!("weekly digest completion could not be saved");
                        }
                        // Keep draining due digests while giving immediate mail a turn.
                        check_at = std::time::Instant::now() + Duration::from_secs(1);
                    }
                    Ok(None) => check_at = std::time::Instant::now() + Duration::from_secs(20),
                    Err(_) => {
                        tracing::warn!("weekly digest could not be scheduled");
                        check_at = std::time::Instant::now() + Duration::from_secs(20);
                    }
                }
            }
            drop(server);
            let notice = match receiver.recv_timeout(check_at.saturating_duration_since(std::time::Instant::now())) {
                Ok(notice) => notice,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let Some(server) = workspace.upgrade() else {
                break;
            };
            let still_allowed = {
                let server = server.lock_or_log();
                server.collab.email_notification_members.contains(&notice.member_id)
                    && server.collab.members.iter().any(|member| member.id == notice.member_id && member.email == notice.recipient)
                    && server.member_page_access(&notice.member_id, &notice.page_id) != crate::collab::Access::None
            };
            drop(server);
            if still_allowed && resend.send(
                &notice.recipient, &notice.idempotency_key, "New activity in ion-of-notes",
                "You were mentioned or received a reply. Open your workspace to see the discussion.",
            ) != DeliveryResult::Accepted {
                tracing::warn!("comment notification email could not be sent");
            }
        }
    });
    if worker.is_ok() {
        server.lock_or_log().set_notification_email_queue(sender);
    } else {
        tracing::warn!("could not start email notification delivery");
    }
}

#[derive(PartialEq, Eq)]
enum DeliveryResult {
    Accepted,
    Retry,
    Rejected,
}

struct Resend {
    agent: ureq::Agent,
    from: String,
    key: String,
}

impl Resend {
    fn send(&self, recipient: &str, key: &str, subject: &str, message: &str) -> DeliveryResult {
        let body = serde_json::json!({
            "from": self.from, "to": [recipient], "subject": subject, "text": message,
        })
        .to_string();
        let response = self
            .agent
            .post("https://api.resend.com/emails")
            .header("Authorization", format!("Bearer {}", self.key.trim()))
            .header("Content-Type", "application/json")
            .header("Idempotency-Key", key)
            .send(body.as_str());
        match response {
            Ok(response) if response.status().is_success() => DeliveryResult::Accepted,
            Ok(response)
                if response.status().is_server_error()
                    || matches!(response.status().as_u16(), 408 | 409 | 429) =>
            {
                DeliveryResult::Retry
            }
            Ok(_) => DeliveryResult::Rejected,
            Err(_) => DeliveryResult::Retry,
        }
    }
}
