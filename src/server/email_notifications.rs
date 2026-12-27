//! Optional email delivery of account notifications and digests (spec-347).

use crate::auth::EmailTestStatus;
use crate::email::{
    DeliveryOutcome, EmailEnv, EmailMessage, EmailTransport, parse_email_config,
    transport_from_config,
};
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
    Comment { page_id: String },
    Test(Arc<EmailTest>),
    Invitation { token: String },
    Account,
}

/// An opt-in or account email for one workspace account.
pub struct NotificationEmail {
    pub recipient: String,
    pub idempotency_key: String,
    pub subject: String,
    pub body: String,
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
            subject: "Your ion-of-notes test email".into(),
            body: "This is the test email you requested from your notification settings.".into(),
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
        let mut body = format!(
            "You were invited to {}. Open ion-of-notes and enter the invitation token when registering with this email address.\n\n{token}",
            self.workspace.name
        );
        if !message.is_empty() {
            body.push_str("\n\nMessage from the inviter\n");
            body.push_str(message);
        }
        self.notification_emails.as_ref().is_some_and(|sender| {
            sender
                .try_send(NotificationEmail {
                    recipient: member.email.clone(),
                    member_id: member.id.clone(),
                    idempotency_key: crate::auth::hash_token(token),
                    subject: "Your ion-of-notes workspace invitation".into(),
                    body,
                    purpose: EmailPurpose::Invitation {
                        token: token.to_owned(),
                    },
                })
                .is_ok()
        })
    }

    /// Queue a service email (verification/reset) for a registered account.
    pub(in crate::server) fn queue_account_email(
        &self,
        email: &str,
        subject: &str,
        body: &str,
        idempotency_key: &str,
    ) -> bool {
        let Some(sender) = &self.notification_emails else {
            return false;
        };
        let member_id = self
            .collab
            .members
            .iter()
            .find(|member| member.email.eq_ignore_ascii_case(email))
            .map(|member| member.id.clone())
            .unwrap_or_else(|| email.to_ascii_lowercase());
        sender
            .try_send(NotificationEmail {
                recipient: email.to_string(),
                member_id,
                idempotency_key: idempotency_key.to_string(),
                subject: subject.to_string(),
                body: body.to_string(),
                purpose: EmailPurpose::Account,
            })
            .is_ok()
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
                    subject: "New activity in ion-of-notes".into(),
                    body: "You were mentioned or received a reply. Open your workspace to see the discussion.".into(),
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

fn send_email(
    transport: &dyn EmailTransport,
    recipient: &str,
    idempotency_key: &str,
    subject: &str,
    text: &str,
) -> DeliveryOutcome {
    transport.send(&EmailMessage {
        to: recipient.to_string(),
        subject: subject.to_string(),
        text: text.to_string(),
        idempotency_key: idempotency_key.to_string(),
    })
}

/// Enable server delivery when an explicit provider configuration is present.
pub(in crate::server) fn configure_email(server: &Arc<Mutex<WorkspaceServer>>) {
    if !server.lock_or_log().requires_auth() {
        return;
    }
    let config = match parse_email_config(&EmailEnv::from_process()) {
        Ok(Some(config)) => config,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!("email delivery configuration is invalid: {error}");
            return;
        }
    };
    let transport = transport_from_config(&config);
    let (sender, receiver) = mpsc::sync_channel::<NotificationEmail>(64);
    let workspace = Arc::downgrade(server);
    let worker = std::thread::Builder::new().name("ion-email-notifications".into()).spawn(move || {
        let mut check_at = std::time::Instant::now();
        loop {
            let Some(server) = workspace.upgrade() else {
                break;
            };
            if std::time::Instant::now() >= check_at {
                use super::weekly_digest::{
                    DIGEST_LEASE_TTL_MS, digest_delivery_worker_lease,
                    release_digest_delivery_outside, renew_digest_delivery_outside,
                };
                let now = jiff::Timestamp::now();
                // Claim worker ownership through cloned wiring outside the
                // shared server mutex (spec 555).
                let (candidates, cluster) = {
                    let server = server.lock_or_log();
                    (
                        server.digest_lease_candidates(now),
                        server.cluster_wiring(),
                    )
                };
                let preclaimed = if let Some(cluster) = &cluster {
                    let now_ms = now.as_millisecond().max(0) as u64;
                    let mut claimed = None;
                    for (page_updates, job) in candidates {
                        match cluster.claim_worker(&job, now_ms, DIGEST_LEASE_TTL_MS) {
                            Ok(Some(lease)) => {
                                claimed = Some((page_updates, lease));
                                break;
                            }
                            Ok(None) => continue,
                            Err(error) => {
                                tracing::warn!(%error, "weekly digest worker lease claim failed");
                                break;
                            }
                        }
                    }
                    claimed
                } else {
                    None
                };
                let delivery = if let Some((page_updates, lease)) = &preclaimed {
                    server
                        .lock_or_log()
                        .claim_digest_with_lease(now, *page_updates, lease)
                } else if cluster.is_some() {
                    Ok(None)
                } else {
                    let mut guard = server.lock_or_log();
                    match guard.claim_weekly_digest(now) {
                        Ok(None) => guard.claim_page_update_digest(now),
                        delivery => delivery,
                    }
                };
                if let Some((_, lease)) = &preclaimed {
                    let consumed = matches!(
                        &delivery,
                        Ok(Some(delivery))
                            if digest_delivery_worker_lease(delivery).is_some_and(|used| {
                                used.job_id == lease.job_id
                                    && used.owner == lease.owner
                                    && used.generation == lease.generation
                                    && used.renewal_revision == lease.renewal_revision
                            })
                    );
                    if !consumed
                        && let Some(cluster) = &cluster
                        && let Err(error) = cluster.release_worker(lease)
                    {
                        tracing::warn!(%error, "stale weekly digest lease release failed");
                    }
                }
                match delivery {
                    Ok(Some(mut delivery)) => {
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
                        let result = send_email(
                            transport.as_ref(),
                            &delivery.recipient,
                            &delivery.idempotency_key,
                            subject,
                            &message,
                        );
                        if result != DeliveryOutcome::Accepted {
                            tracing::warn!("weekly digest email could not be sent");
                        }
                        let now_ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|duration| duration.as_millis() as u64)
                            .unwrap_or(0);
                        let current = match renew_digest_delivery_outside(
                            cluster.as_ref(),
                            &mut delivery,
                            now_ms,
                        ) {
                            Ok(current) => current,
                            Err(error) => {
                                tracing::warn!(%error, "weekly digest worker lease renewal failed");
                                false
                            }
                        };
                        if !current {
                            tracing::warn!(
                                "weekly digest worker lost its lease; discarding stale result"
                            );
                            let _ = release_digest_delivery_outside(
                                cluster.as_ref(),
                                &delivery,
                            );
                        } else if result != DeliveryOutcome::Retry {
                            let completed = server
                                .lock_or_log()
                                .complete_weekly_digest_state(&delivery);
                            if completed.is_err() {
                                tracing::warn!("weekly digest completion could not be saved");
                            }
                            if let Err(error) =
                                release_digest_delivery_outside(cluster.as_ref(), &delivery)
                            {
                                tracing::warn!(%error, "weekly digest worker lease release failed");
                            }
                        } else {
                            if let Err(error) =
                                release_digest_delivery_outside(cluster.as_ref(), &delivery)
                            {
                                tracing::warn!(%error, "weekly digest worker lease release failed");
                            }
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
                        EmailPurpose::Invitation { token } =>
                            server.collab.invite_valid(token, &notice.recipient),
                        EmailPurpose::Account =>
                            server.collab.members.iter().any(|member| {
                                member.email.eq_ignore_ascii_case(&notice.recipient)
                            }),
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
            let outcome = send_email(
                transport.as_ref(),
                &notice.recipient,
                &notice.idempotency_key,
                &notice.subject,
                &notice.body,
            );
            match &notice.purpose {
                EmailPurpose::Test(_) => {
                    notice.finish_test(match outcome {
                        DeliveryOutcome::Accepted => EmailTestStatus::Accepted,
                        DeliveryOutcome::Retry => EmailTestStatus::Unconfirmed,
                        DeliveryOutcome::Rejected => EmailTestStatus::Rejected,
                    });
                }
                EmailPurpose::Invitation { .. } => {
                    if outcome != DeliveryOutcome::Accepted {
                        tracing::warn!("workspace invitation email could not be sent");
                    }
                }
                EmailPurpose::Account => {
                    if outcome != DeliveryOutcome::Accepted {
                        tracing::warn!("account email could not be sent");
                    }
                }
                EmailPurpose::Comment { .. } => {
                    if outcome != DeliveryOutcome::Accepted {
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
