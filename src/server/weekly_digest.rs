//! Durable scheduling for the optional workspace digest.

use super::WorkspaceServer;
use crate::collab::{Access, ChangeOp, CollabState, DigestAttempt, DigestSchedule};
use jiff::{
    Timestamp,
    civil::{Weekday, time},
    tz::Offset,
};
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
    pub page_updates: bool,
    member: String,
    start: i64,
    due: i64,
}

impl DigestSchedule {
    pub(in crate::server) fn new(now: Timestamp) -> Self {
        let today = now.to_zoned_datetime(jiff::tz::TimeZone::UTC).date();
        let morning = Offset::UTC
            .to_timestamp(today.to_datetime(time(8, 0, 0, 0)))
            .unwrap();
        let monday =
            morning.as_second() - i64::from(today.weekday().since(Weekday::Monday)) * 24 * 60 * 60;
        let start = now.as_second();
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
    pub fn claim_weekly_digest(&mut self, now: Timestamp) -> io::Result<Option<DigestDelivery>> {
        self.claim_digest(now, false)
    }

    /// Claim a weekly summary limited to pages the recipient created or follows.
    pub fn claim_page_update_digest(
        &mut self,
        now: Timestamp,
    ) -> io::Result<Option<DigestDelivery>> {
        self.claim_digest(now, true)
    }

    fn claim_digest(
        &mut self,
        now: Timestamp,
        page_updates: bool,
    ) -> io::Result<Option<DigestDelivery>> {
        let (allowed, schedules) = if page_updates {
            (
                self.workspace.settings.allow_page_update_digest,
                &self.collab.page_update_digests,
            )
        } else {
            (
                self.workspace.settings.allow_workspace_digest,
                &self.collab.weekly_digests,
            )
        };
        let now = now.as_second();
        if !allowed
            || !schedules.values().any(|schedule| {
                schedule.due <= now && schedule.attempt.as_ref().is_none_or(|job| job.retry <= now)
            })
        {
            return Ok(None);
        }
        let mut collab = self.collab.clone();
        let schedules = if page_updates {
            &mut collab.page_update_digests
        } else {
            &mut collab.weekly_digests
        };
        let mut changed = false;
        for (member_id, schedule) in schedules {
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
            let eligible = |id: &str| {
                self.workspace.page(id).is_some_and(|page| {
                    !page.trashed
                        && self.member_page_access(member_id, id) != Access::None
                        && (!page_updates
                            || page.created_by == *member_id
                            || (member.role == crate::collab::Role::Owner
                                && page.created_by == "Workspace Owner")
                            || self
                                .collab
                                .page_follows
                                .get(member_id)
                                .is_some_and(|pages| pages.contains(id)))
                })
            };
            if let Some(attempt) = &schedule.attempt {
                if attempt.retry > now {
                    continue;
                }
                if now >= attempt.expires
                    || attempt.recipient != member.email
                    || !attempt.pages.iter().all(|page| eligible(page))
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
                            && eligible(&change.page_id)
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
                    "{}/{}/{member_id}/{}/{}",
                    if page_updates {
                        "page-update-digest"
                    } else {
                        "digest"
                    },
                    self.workspace.settings.id,
                    schedule.start,
                    schedule.due
                )),
                updated_pages: attempt.pages.len(),
                page_updates,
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
        let schedules = if delivery.page_updates {
            &mut collab.page_update_digests
        } else {
            &mut collab.weekly_digests
        };
        if let Some(schedule) = schedules.get_mut(&delivery.member)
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
        let event = self.access_changed_event("digest schedule changed");
        self.commit_collab_candidate(collab, event)
    }
}
