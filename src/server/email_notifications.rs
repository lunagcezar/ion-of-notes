//! Optional Resend delivery of account notifications and digests.

use crate::auth::EmailTestStatus;
use crate::lock::LockExt;
use crate::model::{CommentDto, Mention, RichText};
use std::collections::HashSet;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::contract::{
    CODE_CONFLICT, CODE_RATE_LIMITED, CODE_UNAUTHORIZED, CODE_VALIDATION_ERROR, ConnectionKind,
};
use super::response::{json, v2_error};
use super::{ApiRequest, ApiResponse, Connection, Envelope, WorkspaceServer};

const TEST_COOLDOWN: Duration = Duration::from_secs(60);
const TEST_DEADLINE: Duration = Duration::from_secs(120);

pub(super) struct EmailTest {
    queued_at: Instant,
    status: Mutex<EmailTestStatus>,
}

impl EmailTest {
    pub(in crate::server) fn status(&self) -> EmailTestStatus {
        let status = *self.status.lock_or_log();
        if status == EmailTestStatus::Queued && self.queued_at.elapsed() >= TEST_DEADLINE {
            EmailTestStatus::Unconfirmed
        } else {
            status
        }
    }
}

enum EmailPurpose {
    Comment {
        page_id: String,
    },
    Test(Arc<EmailTest>),
    Invitation {
        token: String,
        message: String,
        workspace: String,
    },
}

/// An opt-in notification for one workspace account.
pub struct NotificationEmail {
    pub recipient: String,
    pub idempotency_key: String,
    member_id: String,
    purpose: EmailPurpose,
}

impl NotificationEmail {
    /// Report the provider's result for a test delivery.
    pub fn finish_test(&self, outcome: EmailTestStatus) {
        if let EmailPurpose::Test(test) = &self.purpose
            && outcome != EmailTestStatus::Queued
        {
            let mut status = test.status.lock_or_log();
            if *status == EmailTestStatus::Queued {
                *status = outcome;
            }
        }
    }
}

impl WorkspaceServer {
    /// Use an out-of-band delivery queue so comment writes never wait on email.
    pub fn set_notification_email_queue(&mut self, sender: SyncSender<NotificationEmail>) {
        self.notification_emails = Some(sender);
    }

    pub(in crate::server) fn queue_test_email(
        &mut self,
        request: &ApiRequest,
        connection: &Connection,
        request_id: &str,
    ) -> ApiResponse {
        let error = |status, code, message| v2_error(status, code, message, request_id, None);
        let member = self
            .collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id);
        let Some(member) = member.filter(|_| connection.kind == ConnectionKind::Session) else {
            return error(401, CODE_UNAUTHORIZED, "Sign in to send a test email.");
        };
        if request
            .body
            .as_ref()
            .is_some_and(|body| !body.trim().is_empty())
        {
            return error(
                400,
                CODE_VALIDATION_ERROR,
                "The test email uses your account address.",
            );
        }
        let Some(sender) = &self.notification_emails else {
            return error(
                409,
                CODE_CONFLICT,
                "This server has no email provider configured.",
            );
        };
        if self.email_tests.get(&member.id).is_some_and(|test| {
            test.queued_at.elapsed() < TEST_COOLDOWN || test.status() == EmailTestStatus::Queued
        }) {
            return error(
                429,
                CODE_RATE_LIMITED,
                "Wait before sending another test email.",
            );
        }
        let test = Arc::new(EmailTest {
            queued_at: Instant::now(),
            status: Mutex::new(EmailTestStatus::Queued),
        });
        let notice = NotificationEmail {
            recipient: member.email.clone(),
            member_id: member.id.clone(),
            idempotency_key: format!("test/{}", uuid::Uuid::new_v4()),
            purpose: EmailPurpose::Test(test.clone()),
        };
        if sender.try_send(notice).is_err() {
            return error(
                503,
                crate::server::contract::CODE_SERVICE_UNAVAILABLE,
                "The email queue is unavailable.",
            );
        }
        self.email_tests.insert(member.id.clone(), test);
        json(202, Envelope::ok(EmailTestStatus::Queued))
    }

    pub(super) fn enqueue_invitation(
        &self,
        member: &crate::collab::Member,
        token: &str,
        message: &str,
    ) -> bool {
        self.notification_emails.as_ref().is_some_and(|sender| {
            sender
                .try_send(NotificationEmail {
                    recipient: member.email.clone(),
                    member_id: member.id.clone(),
                    idempotency_key: crate::auth::hash_token(token),
                    purpose: EmailPurpose::Invitation {
                        token: token.to_owned(),
                        message: message.to_owned(),
                        workspace: self.workspace.name.clone(),
                    },
                })
                .is_ok()
        })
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
                    purpose: EmailPurpose::Comment {
                        page_id: page_id.to_string(),
                    },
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
                let delivery = {
                    let mut server = server.lock_or_log();
                    let now = jiff::Timestamp::now();
                    match server.claim_weekly_digest(now) {
                        Ok(None) => server.claim_page_update_digest(now),
                        delivery => delivery,
                    }
                };
                match delivery {
                    Ok(Some(delivery)) => {
                        let count = delivery.updated_pages;
                        let pages = if count == 1 { "page was" } else { "pages were" };
                        let (subject, scope) = if delivery.page_updates {
                            ("Updates to your ion-of-notes pages", " among the pages you created or follow")
                        } else {
                            ("Your weekly ion-of-notes digest", "")
                        };
                        let message = format!(
                            "{count} {pages} updated by others this week{scope}. Open your workspace to see the activity."
                        );
                        let result = resend.send(
                            &delivery.recipient, &delivery.idempotency_key,
                            subject, &message,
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
                server.collab.members.iter().any(|member| member.id == notice.member_id && member.email == notice.recipient)
                    && match &notice.purpose {
                        EmailPurpose::Invitation { token, .. } =>
                            server.collab.invite_valid(token, &notice.recipient),
                        EmailPurpose::Test(test) => test.status() == EmailTestStatus::Queued,
                        EmailPurpose::Comment { page_id } => {
                            server.collab.email_notification_members.contains(&notice.member_id)
                                && server.member_page_access(&notice.member_id, page_id) != crate::collab::Access::None
                        }
                    }
            };
            drop(server);
            if !still_allowed {
                notice.finish_test(EmailTestStatus::Unconfirmed);
                continue;
            }
            match &notice.purpose {
                EmailPurpose::Test(_) => {
                    let outcome = resend.send(
                        &notice.recipient, &notice.idempotency_key, "Your ion-of-notes test email",
                        "This is the test email you requested from your notification settings.",
                    );
                    notice.finish_test(match outcome {
                        DeliveryResult::Accepted => EmailTestStatus::Accepted,
                        DeliveryResult::Retry => EmailTestStatus::Unconfirmed,
                        DeliveryResult::Rejected => EmailTestStatus::Rejected,
                    });
                }
                EmailPurpose::Invitation { token, message, workspace } => {
                    let mut text = format!(
                        "You were invited to {workspace}. Open ion-of-notes and enter the invitation token when registering with this email address.\n\n{token}"
                    );
                    if !message.is_empty() {
                        text.push_str("\n\nMessage from the inviter\n");
                        text.push_str(message);
                    }
                    if resend.send(
                        &notice.recipient, &notice.idempotency_key, "Your ion-of-notes workspace invitation", &text,
                    ) != DeliveryResult::Accepted {
                        tracing::warn!("workspace invitation email could not be sent");
                    }
                }
                EmailPurpose::Comment { .. } => {
                    if resend.send(
                        &notice.recipient, &notice.idempotency_key, "New activity in ion-of-notes",
                        "You were mentioned or received a reply. Open your workspace to see the discussion.",
                    ) != DeliveryResult::Accepted {
                        tracing::warn!("comment notification email could not be sent");
                    }
                }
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
