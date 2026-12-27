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
pub(crate) const DIGEST_LEASE_TTL_MS: u64 = 5 * 60 * 1000;

fn digest_job_id(
    workspace_id: &str,
    page_updates: bool,
    member_id: &str,
    start: i64,
    due: i64,
) -> String {
    format!(
        "digest:{}:{}:{member_id}:{start}:{due}",
        if page_updates { "page" } else { "weekly" },
        workspace_id
    )
}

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
        self.with_cluster_guard(|server| server.claim_digest_local(now, false, None))
    }

    /// Claim a weekly summary limited to pages the recipient created or follows.
    pub fn claim_page_update_digest(
        &mut self,
        now: Timestamp,
    ) -> io::Result<Option<DigestDelivery>> {
        self.with_cluster_guard(|server| server.claim_digest_local(now, true, None))
    }

    /// List deterministic worker-lease candidates derived from the current
    /// schedule snapshot. The email worker claims one outside the shared
    /// server mutex before calling `claim_digest_with_lease` (spec 555).
    pub fn digest_lease_candidates(&self, now: Timestamp) -> Vec<(bool, String)> {
        let now_s = now.as_second();
        let workspace_id = &self.workspace.settings.id;
        let mut candidates = Vec::new();
        for page_updates in [false, true] {
            let allowed = if page_updates {
                self.workspace.settings.allow_page_update_digest
            } else {
                self.workspace.settings.allow_workspace_digest
            };
            if !allowed {
                continue;
            }
            let schedules = if page_updates {
                &self.collab.page_update_digests
            } else {
                &self.collab.weekly_digests
            };
            for (member_id, schedule) in schedules {
                let Some(member) = self.collab.members.iter().find(|m| m.id == *member_id) else {
                    continue;
                };
                if let Some(attempt) = &schedule.attempt {
                    if attempt.retry > now_s
                        || now_s >= attempt.expires
                        || attempt.recipient != member.email
                    {
                        continue;
                    }
                    candidates.push((
                        page_updates,
                        digest_job_id(
                            workspace_id,
                            page_updates,
                            member_id,
                            schedule.start,
                            schedule.due,
                        ),
                    ));
                } else if schedule.due <= now_s {
                    let missed = (now_s - schedule.due) / WEEK;
                    let (start, due) = if missed > 0 {
                        let due = schedule.due + missed * WEEK;
                        (due - WEEK, due)
                    } else {
                        (schedule.start, schedule.due)
                    };
                    candidates.push((
                        page_updates,
                        digest_job_id(workspace_id, page_updates, member_id, start, due),
                    ));
                }
            }
        }
        candidates
    }

    /// Claim a due digest using a worker lease already acquired outside the
    /// shared server lock. A non-matching/stale lease is skipped (spec 555).
    pub fn claim_digest_with_lease(
        &mut self,
        now: Timestamp,
        page_updates: bool,
        lease: &JobLease,
    ) -> io::Result<Option<DigestDelivery>> {
        let lease = lease.clone();
        self.with_cluster_guard(|server| server.claim_digest_local(now, page_updates, Some(&lease)))
    }

    fn claim_digest_local(
        &mut self,
        now_at: Timestamp,
        page_updates: bool,
        preclaimed: Option<&JobLease>,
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
            let job = digest_job_id(&workspace_id, page_updates, member_id.as_str(), start, due);
            let lease = if let Some(cluster) = &self.cluster {
                match preclaimed {
                    Some(lease) if lease.owner == cluster.node_id() && lease.job_id == job => {
                        Some(lease.clone())
                    }
                    Some(_) => continue,
                    None => match self.claim_worker_job(&job, now_ms, DIGEST_LEASE_TTL_MS)? {
                        Some(lease) => Some(lease),
                        None => continue,
                    },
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

    /// Advance the schedule after a successful or permanently rejected delivery
    /// without releasing the worker lease while holding the shared server lock.
    pub(crate) fn complete_weekly_digest_state(
        &mut self,
        delivery: &DigestDelivery,
    ) -> io::Result<()> {
        self.with_cluster_guard(|server| server.complete_weekly_digest_local(delivery))
    }

    /// Advance the schedule after a successful or permanently rejected delivery.
    pub fn complete_weekly_digest(&mut self, delivery: &DigestDelivery) -> io::Result<()> {
        let result = self.complete_weekly_digest_state(delivery);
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
        let cluster = self.cluster_wiring();
        renew_digest_delivery_outside(cluster.as_ref(), delivery, now_ms)
    }

    /// Release clustered worker ownership for a retried or discarded delivery.
    pub fn release_digest_delivery(&self, delivery: &DigestDelivery) -> io::Result<()> {
        let cluster = self.cluster_wiring();
        release_digest_delivery_outside(cluster.as_ref(), delivery)
    }

    fn persist_digest_schedule(&mut self, collab: CollabState) -> io::Result<()> {
        let event = self.access_changed_event("digest schedule changed");
        self.commit_collab_candidate(collab, event)
    }
}

/// Renew a digest worker lease using a wiring cloned outside the shared
/// server lock (spec 555).
pub(crate) fn renew_digest_delivery_outside(
    cluster: Option<&crate::cluster::ClusterWiring>,
    delivery: &mut DigestDelivery,
    now_ms: u64,
) -> io::Result<bool> {
    match (&delivery.worker_lease, cluster) {
        (Some(lease), Some(cluster)) => {
            match cluster.renew_worker(lease, now_ms, DIGEST_LEASE_TTL_MS)? {
                Some(renewed) => {
                    delivery.worker_lease = Some(renewed);
                    Ok(true)
                }
                None => Ok(false),
            }
        }
        (Some(_), None) => Ok(false),
        (None, _) => Ok(true),
    }
}

/// Release a digest worker lease using a wiring cloned outside the shared
/// server lock (spec 555).
pub(crate) fn release_digest_delivery_outside(
    cluster: Option<&crate::cluster::ClusterWiring>,
    delivery: &DigestDelivery,
) -> io::Result<()> {
    if let (Some(lease), Some(cluster)) = (&delivery.worker_lease, cluster) {
        cluster.release_worker(lease)?;
    }
    Ok(())
}

pub(crate) fn digest_delivery_worker_lease(delivery: &DigestDelivery) -> Option<&JobLease> {
    delivery.worker_lease.as_ref()
}
