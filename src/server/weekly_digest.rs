//! Durable scheduling for the optional workspace digest.

use super::WorkspaceServer;
use crate::collab::{Access, ChangeOp, CollabState, DigestAttempt, DigestSchedule};
use chrono::{DateTime, Datelike, Utc};
use std::collections::BTreeSet;
use std::io;

const WEEK: i64 = 7 * 24 * 60 * 60;
const RETRY_DELAY: i64 = 5 * 60;
const RETRY_WINDOW: i64 = 23 * 60 * 60;

/// A persisted delivery available to the email worker.
pub struct DigestDelivery {
    pub recipient: String,
    pub idempotency_key: String,
    pub updated_pages: usize,
    member: String,
    start: i64,
    due: i64,
}

impl DigestSchedule {
    pub(in crate::server) fn new(now: DateTime<Utc>) -> Self {
        let today = now.date_naive().and_hms_opt(8, 0, 0).unwrap();
        let monday = today.and_utc().timestamp()
            - i64::from(now.weekday().num_days_from_monday()) * 24 * 60 * 60;
        let start = now.timestamp();
        Self {
            start,
            due: if monday > start {
                monday
            } else {
                monday + WEEK
            },
            attempt: None,
        }
    }

    fn advance(&mut self) {
        self.start = self.due;
        self.due += WEEK;
        self.attempt = None;
    }
}

impl WorkspaceServer {
    /// Claim a due digest and persist its retry lease before contacting the provider.
    pub fn claim_weekly_digest(
        &mut self,
        now: DateTime<Utc>,
    ) -> io::Result<Option<DigestDelivery>> {
        if !self.workspace.settings.allow_workspace_digest {
            return Ok(None);
        }
        let now = now.timestamp();
        if !self.collab.weekly_digests.values().any(|schedule| {
            schedule.due <= now && schedule.attempt.as_ref().is_none_or(|job| job.retry <= now)
        }) {
            return Ok(None);
        }
        let mut collab = self.collab.clone();
        let mut changed = false;
        for (member_id, schedule) in &mut collab.weekly_digests {
            if schedule.due > now {
                continue;
            }
            let Some(member) = self
                .collab
                .members
                .iter()
                .find(|item| item.id == *member_id)
            else {
                continue;
            };
            let can_read = |page: &str| {
                self.workspace.page(page).is_some()
                    && self.member_page_access(member_id, page) != Access::None
            };
            if let Some(attempt) = &schedule.attempt {
                if attempt.retry > now {
                    continue;
                }
                if now >= attempt.expires
                    || attempt.recipient != member.email
                    || !attempt.pages.iter().all(|page| can_read(page))
                {
                    schedule.advance();
                    changed = true;
                    continue;
                }
            } else {
                // After downtime, report the most recent completed week.
                let missed = (now - schedule.due) / WEEK;
                if missed > 0 {
                    schedule.due += missed * WEEK;
                    schedule.start = schedule.due - WEEK;
                }
                let pages: BTreeSet<String> = self
                    .collab
                    .changes
                    .iter()
                    .filter(|change| {
                        matches!(change.op, ChangeOp::Create | ChangeOp::Update)
                            && change.actor != *member_id
                            && change
                                .occurred_at
                                .is_some_and(|when| schedule.start <= when && when < schedule.due)
                            && can_read(&change.page_id)
                    })
                    .map(|change| change.page_id.clone())
                    .collect();
                if pages.is_empty() {
                    schedule.advance();
                    changed = true;
                    continue;
                }
                schedule.attempt = Some(DigestAttempt {
                    recipient: member.email.clone(),
                    pages: pages.into_iter().collect(),
                    expires: now + RETRY_WINDOW,
                    retry: now,
                });
            }
            let attempt = schedule
                .attempt
                .as_mut()
                .expect("the delivery has been prepared");
            attempt.retry = (now + RETRY_DELAY).min(attempt.expires);
            let delivery = DigestDelivery {
                recipient: attempt.recipient.clone(),
                idempotency_key: crate::auth::hash_token(&format!(
                    "digest/{}/{member_id}/{}/{}",
                    self.workspace.settings.id, schedule.start, schedule.due
                )),
                updated_pages: attempt.pages.len(),
                member: member_id.clone(),
                start: schedule.start,
                due: schedule.due,
            };
            self.persist_digest_schedule(collab)?;
            return Ok(Some(delivery));
        }
        if changed {
            self.persist_digest_schedule(collab)?;
        }
        Ok(None)
    }

    /// Advance the schedule after a successful or permanently rejected delivery.
    pub fn complete_weekly_digest(&mut self, delivery: &DigestDelivery) -> io::Result<()> {
        let mut collab = self.collab.clone();
        if let Some(schedule) = collab.weekly_digests.get_mut(&delivery.member)
            && schedule.due == delivery.due
            && schedule.start == delivery.start
            && schedule.attempt.is_some()
        {
            schedule.advance();
            self.persist_digest_schedule(collab)?;
        }
        Ok(())
    }

    fn persist_digest_schedule(&mut self, collab: CollabState) -> io::Result<()> {
        self.flush_persistence();
        self.persistence.collab_store.persist(&collab)?;
        self.collab = collab;
        Ok(())
    }
}
