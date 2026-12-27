//! Durable scheduling for the optional workspace digest.

use super::WorkspaceServer;
use crate::cluster::JobLease;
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
const DIGEST_LEASE_TTL_MS: u64 = 5 * 60 * 1000;

/// A persisted delivery available to the email worker.
pub struct DigestDelivery {
    pub recipient: String,
    pub idempotency_key: String,
    pub updated_pages: usize,
    pub page_updates: bool,
    member: String,
    start: i64,
    due: i64,
    worker_lease: Option<JobLease>,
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
        self.with_cluster_guard(|server| server.claim_digest_local(now, false))
    }

    /// Claim a weekly summary limited to pages the recipient created or follows.
    pub fn claim_page_update_digest(
        &mut self,
        now: Timestamp,
    ) -> io::Result<Option<DigestDelivery>> {
        self.with_cluster_guard(|server| server.claim_digest_local(now, true))
    }

    fn claim_digest_local(
        &mut self,
        now_at: Timestamp,
        page_updates: bool,
    ) -> io::Result<Option<DigestDelivery>> {
        let allowed = if page_updates {
            self.workspace.settings.allow_page_update_digest
        } else {
            self.workspace.settings.allow_workspace_digest
        };
        let now = now_at.as_second();
        let due = if page_updates {
            &self.collab.page_update_digests
        } else {
            &self.collab.weekly_digests
        };
        if !allowed
            || !due.values().any(|schedule| {
                schedule.due <= now && schedule.attempt.as_ref().is_none_or(|job| job.retry <= now)
            })
        {
            return Ok(None);
        }
        let now_ms = now_at.as_millisecond().max(0) as u64;
        let workspace_id = self.workspace.settings.id.clone();
        let mut collab = self.collab.clone();
        let mut changed = false;
        let schedules = if page_updates {
            &mut collab.page_update_digests
        } else {
            &mut collab.weekly_digests
        };
        for (member_id, schedule) in schedules.iter_mut() {
            if schedule.due > now {
                continue;
            }
            let Some(member) = self
                .collab
                .members
                .iter()
                .find(|item| item.id == *member_id)
                .cloned()
            else {
                continue;
            };
            let member_id = member_id.clone();
            let eligible = |id: &str| {
                self.workspace.page(id).is_some_and(|page| {
                    !page.trashed
                        && self.member_page_access(&member_id, id) != Access::None
                        && (!page_updates
                            || page.created_by == member_id
                            || (member.role == crate::collab::Role::Owner
                                && page.created_by == "Workspace Owner")
                            || self
                                .collab
                                .page_follows
                                .get(&member_id)
                                .is_some_and(|pages| pages.contains(id)))
                })
            };
            let (start, due, recipient, pages, is_new) = if let Some(attempt) = &schedule.attempt {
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
                (
                    schedule.start,
                    schedule.due,
                    attempt.recipient.clone(),
                    attempt.pages.clone(),
                    false,
                )
            } else {
                // After downtime, report the most recent completed week.
                let missed = (now - schedule.due) / WEEK;
                let (start, due) = if missed > 0 {
                    let due = schedule.due + missed * WEEK;
                    (due - WEEK, due)
                } else {
                    (schedule.start, schedule.due)
                };
                let pages: BTreeSet<String> = self
                    .collab
                    .changes
                    .iter()
                    .filter(|change| {
                        matches!(change.op, ChangeOp::Create | ChangeOp::Update)
                            && change.actor != member_id
                            && change
                                .occurred_at
                                .is_some_and(|when| start <= when && when < due)
                            && eligible(&change.page_id)
                    })
                    .map(|change| change.page_id.clone())
                    .collect();
                if pages.is_empty() {
                    schedule.start = start;
                    schedule.due = due;
                    schedule.advance();
                    changed = true;
                    continue;
                }
                (
                    start,
                    due,
                    member.email.clone(),
                    pages.into_iter().collect(),
                    true,
                )
            };
            let lease = if self.cluster.is_some() {
                let job = format!(
                    "digest:{}:{}:{member_id}:{start}:{due}",
                    if page_updates { "page" } else { "weekly" },
                    workspace_id
                );
                match self.claim_worker_job(&job, now_ms, DIGEST_LEASE_TTL_MS)? {
                    Some(lease) => Some(lease),
                    None => continue,
                }
            } else {
                None
            };
            if is_new {
                schedule.start = start;
                schedule.due = due;
                schedule.attempt = Some(DigestAttempt {
                    recipient: recipient.clone(),
                    pages: pages.clone(),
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
                recipient,
                idempotency_key: crate::auth::hash_token(&format!(
                    "{}/{}/{member_id}/{start}/{due}",
                    if page_updates {
                        "page-update-digest"
                    } else {
                        "digest"
                    },
                    workspace_id
                )),
                updated_pages: pages.len(),
                page_updates,
                member: member_id,
                start,
                due,
                worker_lease: lease,
            };
            if let Err(error) = self.persist_digest_schedule(collab) {
                if let Some(lease) = &delivery.worker_lease {
                    let _ = self.release_worker_job(lease);
                }
                return Err(error);
            }
            return Ok(Some(delivery));
        }
        if changed {
            self.persist_digest_schedule(collab)?;
        }
        Ok(None)
    }

    /// Advance the schedule after a successful or permanently rejected delivery.
    pub fn complete_weekly_digest(&mut self, delivery: &DigestDelivery) -> io::Result<()> {
        let result =
            self.with_cluster_guard(|server| server.complete_weekly_digest_local(delivery));
        if let Some(lease) = &delivery.worker_lease {
            let _ = self.release_worker_job(lease);
        }
        result
    }

    fn complete_weekly_digest_local(&mut self, delivery: &DigestDelivery) -> io::Result<()> {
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

    /// Renew the digest delivery's clustered worker ownership before applying
    /// its result. Non-clustered deliveries are always current.
    pub fn renew_digest_delivery(
        &self,
        delivery: &mut DigestDelivery,
        now_ms: u64,
    ) -> io::Result<bool> {
        match &delivery.worker_lease {
            Some(lease) => match self.renew_worker_job(lease, now_ms, DIGEST_LEASE_TTL_MS)? {
                Some(renewed) => {
                    delivery.worker_lease = Some(renewed);
                    Ok(true)
                }
                None => Ok(false),
            },
            None => Ok(true),
        }
    }

    /// Release clustered worker ownership for a retried or discarded delivery.
    pub fn release_digest_delivery(&self, delivery: &DigestDelivery) -> io::Result<()> {
        if let Some(lease) = &delivery.worker_lease {
            self.release_worker_job(lease)?;
        }
        Ok(())
    }

    fn persist_digest_schedule(&mut self, collab: CollabState) -> io::Result<()> {
        let event = self.access_changed_event("digest schedule changed");
        self.commit_collab_candidate(collab, event)
    }
}
