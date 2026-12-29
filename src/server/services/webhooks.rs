//! Webhook subscription, delivery and v2 route use cases.

use super::super::WebhookSender;
use super::super::contract::{
    CODE_INVALID_JSON, CODE_NOT_FOUND, CODE_SERVICE_UNAVAILABLE, CODE_VALIDATION_ERROR,
};
use super::super::error::{HandlerResult, fail, ok};
use super::super::response::{json, parse_body, v2_error};
use super::super::{ApiRequest, ApiResponse, Envelope, Method, WorkspaceServer};
use crate::collab::CollabState;
use crate::model::now_iso;
use crate::webhooks::{
    EntityRef, MAX_WEBHOOK_DELIVERIES, SubscriptionStatus, WebhookCreatedDto, WebhookDelivery,
    WebhookEvent, WebhookEventType, WebhookRequeueInput, WebhookRetryOutcome, WebhookStats,
    WebhookSubscription, WebhookSubscriptionDto, WebhookSubscriptionInput,
    WebhookVerificationInput, aggregate_events, is_allowed_url, sign,
};
use std::sync::Arc;

/// Hard bound for events waiting to become deliveries. The delivery outbox has
/// its own, larger bound and never discards pending deliveries (spec-139).
const MAX_WEBHOOK_QUEUE: usize = 2_000;

/// One delivery ready to be sent outside the server lock.
#[derive(Debug, Clone)]
pub(crate) struct WebhookSendJob {
    pub(crate) delivery_id: String,
    pub(crate) url: String,
    pub(crate) payload: String,
    pub(crate) signature: String,
}

impl WebhookSendJob {
    /// Send this job and pair the outcome with the delivery id.
    pub(crate) fn send(self, sender: &dyn WebhookSender) -> WebhookSendResult {
        let result = sender.send(&self.url, &self.payload, &self.signature);
        WebhookSendResult {
            delivery_id: self.delivery_id,
            result,
        }
    }
}

/// Owned webhook runtime state and delivery helpers extracted from
/// `WorkspaceServer` (spec-374).
pub(crate) struct WebhookService {
    allow_insecure: bool,
    sender: Arc<dyn WebhookSender>,
    /// False when the last outbox persistence failed; the worker then refuses
    /// to send records that a restart would not replay (spec-139).
    outbox_durable: bool,
}

impl WebhookService {
    pub(crate) fn new() -> Self {
        Self {
            allow_insecure: false,
            sender: Arc::new(crate::server::UreqWebhookSender::new()),
            outbox_durable: true,
        }
    }

    pub(crate) fn set_allow_insecure(&mut self, allow: bool) {
        self.allow_insecure = allow;
        self.sender.allow_private_targets(allow);
    }

    pub(crate) fn sender(&self) -> Arc<dyn WebhookSender> {
        Arc::clone(&self.sender)
    }

    pub(crate) fn set_sender(&mut self, sender: Arc<dyn WebhookSender>) {
        self.sender = sender;
    }

    pub(crate) fn outbox_durable(&self) -> bool {
        self.outbox_durable
    }

    pub(crate) fn set_outbox_durable(&mut self, durable: bool) {
        self.outbox_durable = durable;
    }

    pub(crate) fn backoff_time(attempts: u8) -> String {
        backoff_time(attempts)
    }

    pub(crate) fn stats(collab: &crate::collab::CollabState) -> WebhookStats {
        WebhookStats {
            pending: collab.webhook_queue.len(),
            dead_letters: collab
                .webhook_deliveries
                .iter()
                .filter(|delivery| delivery.dead_lettered)
                .count(),
            deliveries: collab.webhook_deliveries.len(),
        }
    }

    pub(crate) fn create_subscription(
        &self,
        collab: &mut crate::collab::CollabState,
        input: WebhookSubscriptionInput,
    ) -> Result<WebhookSubscription, String> {
        if input.url.trim().is_empty() || input.events.is_empty() {
            return Err("url and at least one event are required".to_string());
        }
        if !is_allowed_url(&input.url, self.allow_insecure) {
            return Err(
                "webhook URL must be HTTPS (loopback HTTP requires the development override)"
                    .to_string(),
            );
        }
        let subscription = WebhookSubscription {
            id: format!("wh-{}", uuid::Uuid::new_v4()),
            url: input.url,
            events: input.events,
            verification_token: format!("secret_{}", uuid::Uuid::new_v4().simple()),
            status: SubscriptionStatus::Pending,
            created_at: now_iso(),
        };
        collab.webhooks.push(subscription.clone());
        Ok(subscription)
    }

    pub(crate) fn verify_subscription(
        collab: &mut crate::collab::CollabState,
        id: &str,
        token: &str,
    ) -> Result<(), String> {
        let Some(subscription) = collab
            .webhooks
            .iter_mut()
            .find(|subscription| subscription.id == id)
        else {
            return Err("webhook not found".to_string());
        };
        if subscription.verification_token != token {
            return Err("verification token does not match".to_string());
        }
        subscription.status = SubscriptionStatus::Active;
        Ok(())
    }

    pub(crate) fn delete_subscription(
        collab: &mut crate::collab::CollabState,
        id: &str,
    ) -> Result<(), String> {
        let before = collab.webhooks.len();
        collab.webhooks.retain(|subscription| subscription.id != id);
        if collab.webhooks.len() == before {
            return Err("webhook not found".to_string());
        }
        Ok(())
    }

    pub(crate) fn requeue_delivery(
        collab: &mut crate::collab::CollabState,
        id: &str,
    ) -> Result<WebhookDelivery, String> {
        let Some(delivery) = collab
            .webhook_deliveries
            .iter_mut()
            .find(|delivery| delivery.id == id)
        else {
            return Err("delivery not found".to_string());
        };
        delivery.dead_lettered = false;
        delivery.delivered = false;
        delivery.attempts = 0;
        delivery.last_error = None;
        delivery.next_attempt_at = Some(now_iso());
        Ok(delivery.clone())
    }

    pub(crate) fn retry_pending(collab: &mut crate::collab::CollabState) {
        let now = now_iso();
        for delivery in &mut collab.webhook_deliveries {
            if !delivery.delivered && !delivery.dead_lettered {
                delivery.next_attempt_at = Some(now.clone());
            }
        }
    }

    pub(crate) fn enqueue_delivery(
        collab: &mut crate::collab::CollabState,
        subscription: &WebhookSubscription,
        mut event: WebhookEvent,
        now: &str,
    ) -> bool {
        if collab.webhook_deliveries.len() >= MAX_WEBHOOK_DELIVERIES
            && !collab
                .webhook_deliveries
                .iter()
                .any(|delivery| delivery.delivered || delivery.dead_lettered)
        {
            // Backpressure: never discard a pending delivery just to respect
            // the retention bound (spec-139).
            return false;
        }
        event.attempt_number = 1;
        let payload = serde_json::to_string(&event).unwrap_or_default();
        collab.webhook_deliveries.push(WebhookDelivery {
            id: format!("delivery-{}", uuid::Uuid::new_v4()),
            subscription_id: subscription.id.clone(),
            event_id: event.id.clone(),
            payload,
            attempts: 0,
            last_status: None,
            last_error: None,
            delivered: false,
            next_attempt_at: Some(now.to_string()),
            dead_lettered: false,
        });
        true
    }

    pub(crate) fn prune_deliveries(collab: &mut crate::collab::CollabState) {
        while collab.webhook_deliveries.len() > MAX_WEBHOOK_DELIVERIES {
            let Some(position) = collab
                .webhook_deliveries
                .iter()
                .position(|delivery| delivery.delivered || delivery.dead_lettered)
            else {
                // Everything left is pending; keep it and stop adding new
                // deliveries instead of dropping one (spec-139).
                break;
            };
            collab.webhook_deliveries.remove(position);
        }
    }

    /// Collect due deliveries as send jobs. Pure state mutation; the caller
    /// persists the outbox when `changed` is true.
    pub(crate) fn prepare_jobs(
        &self,
        collab: &mut crate::collab::CollabState,
    ) -> (Vec<WebhookSendJob>, bool) {
        let now = jiff::Timestamp::now();
        let subscriptions: std::collections::HashMap<&str, &WebhookSubscription> = collab
            .webhooks
            .iter()
            .map(|subscription| (subscription.id.as_str(), subscription))
            .collect();
        let mut jobs = Vec::new();
        let mut changed = false;
        for delivery in &mut collab.webhook_deliveries {
            if delivery.delivered || delivery.dead_lettered {
                continue;
            }
            if delivery.attempts >= 8 {
                delivery.dead_lettered = true;
                delivery.next_attempt_at = None;
                changed = true;
                continue;
            }
            if let Some(next) = delivery
                .next_attempt_at
                .as_deref()
                .and_then(|value| value.parse::<jiff::Timestamp>().ok())
                && next > now
            {
                continue;
            }
            let Some(subscription) = subscriptions.get(delivery.subscription_id.as_str()) else {
                continue;
            };
            let signature = sign(&subscription.verification_token, &delivery.payload);
            jobs.push(WebhookSendJob {
                delivery_id: delivery.id.clone(),
                url: subscription.url.clone(),
                payload: delivery.payload.clone(),
                signature,
            });
        }
        (jobs, changed)
    }

    /// Apply the results of jobs sent outside the lock. Returns true when any
    /// delivery state changed.
    pub(crate) fn apply_delivery_results(
        collab: &mut crate::collab::CollabState,
        results: Vec<WebhookSendResult>,
    ) -> bool {
        let mut changed = false;
        for result in results {
            let Some(delivery) = collab
                .webhook_deliveries
                .iter_mut()
                .find(|delivery| delivery.id == result.delivery_id)
            else {
                continue;
            };
            delivery.attempts = delivery.attempts.saturating_add(1);
            changed = true;
            match result.result {
                Ok(status) => {
                    delivery.last_status = Some(status);
                    delivery.last_error = None;
                    let delivered = (200..300).contains(&status);
                    delivery.delivered = delivered;
                    delivery.dead_lettered = !delivered && delivery.attempts >= 8;
                    delivery.next_attempt_at = if delivered || delivery.dead_lettered {
                        None
                    } else {
                        Some(Self::backoff_time(delivery.attempts))
                    };
                }
                Err(error) => {
                    delivery.last_status = None;
                    delivery.last_error = Some(error);
                    delivery.dead_lettered = delivery.attempts >= 8;
                    delivery.next_attempt_at = if delivery.dead_lettered {
                        None
                    } else {
                        Some(Self::backoff_time(delivery.attempts))
                    };
                }
            }
        }
        changed
    }
}

/// The outcome of one send, applied under the lock in a second step.
#[derive(Debug)]
pub(crate) struct WebhookSendResult {
    pub(crate) delivery_id: String,
    pub(crate) result: Result<u16, String>,
}

impl WorkspaceServer {
    pub fn list_webhooks(&self) -> &[WebhookSubscription] {
        &self.collab.webhooks
    }

    pub fn create_webhook(
        &mut self,
        input: WebhookSubscriptionInput,
    ) -> Result<WebhookSubscription, String> {
        let mut candidate = self.collab.clone();
        let subscription = self.webhooks.create_subscription(&mut candidate, input)?;
        let event = self.access_changed_event("webhook subscription created");
        self.commit_collab_candidate(candidate, event)
            .map_err(|error| error.to_string())?;
        Ok(subscription)
    }

    pub fn verify_webhook(&mut self, id: &str, token: &str) -> Result<(), String> {
        let mut candidate = self.collab.clone();
        WebhookService::verify_subscription(&mut candidate, id, token)?;
        let event = self.access_changed_event("webhook subscription verified");
        self.commit_collab_candidate(candidate, event)
            .map_err(|error| error.to_string())
    }

    pub fn delete_webhook(&mut self, id: &str) -> Result<(), String> {
        let mut candidate = self.collab.clone();
        WebhookService::delete_subscription(&mut candidate, id)?;
        let event = self.access_changed_event("webhook subscription deleted");
        self.commit_collab_candidate(candidate, event)
            .map_err(|error| error.to_string())
    }

    pub fn webhook_deliveries(&self) -> &[WebhookDelivery] {
        &self.collab.webhook_deliveries
    }

    /// Counts for `/metrics` and the delivery API.
    pub fn webhook_stats(&self) -> WebhookStats {
        WebhookService::stats(&self.collab)
    }

    /// Deliveries that exhausted the retry budget.
    pub fn dead_letter_deliveries(&self) -> Vec<WebhookDelivery> {
        self.collab
            .webhook_deliveries
            .iter()
            .filter(|delivery| delivery.dead_lettered)
            .cloned()
            .collect()
    }

    /// Reset a dead-lettered delivery so the worker can try again.
    pub fn requeue_webhook_delivery(&mut self, id: &str) -> Result<WebhookDelivery, String> {
        let mut candidate = self.collab.clone();
        let updated = WebhookService::requeue_delivery(&mut candidate, id)?;
        let event = self.access_changed_event("webhook delivery requeued");
        self.commit_collab_candidate(candidate, event)
            .map_err(|error| error.to_string())?;
        Ok(updated)
    }

    /// Queue an event for the delivery worker. No network I/O happens here:
    /// the write path holds the workspace lock.
    pub fn emit_webhook(
        &mut self,
        event_type: WebhookEventType,
        entity_type: &str,
        entity_id: &str,
        data: impl Into<String>,
    ) {
        let data =
            if self.workspace.settings.content_mode == crate::model::WorkspaceContentMode::E2ee {
                "{}".to_string()
            } else {
                data.into()
            };
        let actor = self.current_actor();
        let workspace_id = self.workspace.settings.id.clone();
        let subscriptions: Vec<WebhookSubscription> = self
            .collab
            .webhooks
            .iter()
            .filter(|subscription| {
                subscription.status == SubscriptionStatus::Active
                    && subscription.events.contains(&event_type)
            })
            .cloned()
            .collect();
        if subscriptions.is_empty() {
            return;
        }
        for subscription in subscriptions {
            let event = WebhookEvent::new(
                workspace_id.clone(),
                subscription.id.clone(),
                event_type,
                EntityRef {
                    id: entity_id.to_string(),
                    r#type: entity_type.to_string(),
                },
                actor.clone(),
                data.clone(),
            );
            if event_type.is_aggregated()
                && let Some(existing) = self.collab.webhook_queue.iter_mut().find(|existing| {
                    existing.subscription_id == event.subscription_id
                        && existing.entity.id == event.entity.id
                        && existing.r#type == event.r#type
                })
            {
                *existing = event;
            } else if self.collab.webhook_queue.len() < MAX_WEBHOOK_QUEUE {
                self.collab.webhook_queue.push(event);
            } else {
                eprintln!(
                    "webhook queue is full ({MAX_WEBHOOK_QUEUE}); dropping event for {}",
                    event.subscription_id
                );
            }
        }
        self.persist_outbox();
    }

    /// Move queued events into persisted delivery records. This is the first
    /// half of the worker cycle and performs no network I/O, so the caller can
    /// release the server lock before sending.
    pub fn flush_webhooks(&mut self) {
        if self.has_cluster() {
            if let Err(error) = self.with_cluster_guard(|server| {
                server.flush_webhooks_local();
                Ok(())
            }) {
                tracing::warn!(%error, "webhook flush coordination failed");
            }
        } else {
            self.flush_webhooks_local();
        }
    }

    fn flush_webhooks_local(&mut self) {
        let mut candidate = self.collab.clone();
        let queued = std::mem::take(&mut candidate.webhook_queue);
        if queued.is_empty() {
            return;
        }
        let now = now_iso();
        let mut refused = Vec::new();
        for event in aggregate_events(queued) {
            if let Some(subscription) = candidate
                .webhooks
                .iter()
                .find(|subscription| subscription.id == event.subscription_id)
                .cloned()
                && !WebhookService::enqueue_delivery(
                    &mut candidate,
                    &subscription,
                    event.clone(),
                    &now,
                )
            {
                refused.push(event);
            }
        }
        // Backpressure: keep refused events for a later tick instead of
        // discarding them (spec-139).
        for event in refused.into_iter().rev() {
            candidate.webhook_queue.insert(0, event);
        }
        WebhookService::prune_deliveries(&mut candidate);
        self.commit_outbox_candidate(candidate);
    }

    /// Collect due deliveries as send jobs. The caller sends them outside the
    /// server lock and then calls [`Self::apply_webhook_delivery_results`].
    pub(crate) fn prepare_webhook_deliveries(&mut self) -> Vec<WebhookSendJob> {
        if self.has_cluster() {
            match self.with_cluster_guard(|server| Ok(server.prepare_webhook_deliveries_local())) {
                Ok(jobs) => jobs,
                Err(error) => {
                    tracing::warn!(%error, "webhook delivery preparation coordination failed");
                    Vec::new()
                }
            }
        } else {
            self.prepare_webhook_deliveries_local()
        }
    }

    fn prepare_webhook_deliveries_local(&mut self) -> Vec<WebhookSendJob> {
        // Never send a record the durable store does not have yet
        // (spec-139).
        if !self.webhooks.outbox_durable() && !self.persist_outbox() {
            return Vec::new();
        }
        let mut candidate = self.collab.clone();
        let (jobs, changed) = self.webhooks.prepare_jobs(&mut candidate);
        if changed && !self.commit_outbox_candidate(candidate) {
            return Vec::new();
        }
        jobs
    }

    /// Apply the results of jobs sent outside the lock.
    pub(crate) fn apply_webhook_delivery_results(&mut self, results: Vec<WebhookSendResult>) {
        if self.has_cluster() {
            if let Err(error) = self.with_cluster_guard(move |server| {
                server.apply_webhook_delivery_results_local(results);
                Ok(())
            }) {
                tracing::warn!(%error, "webhook delivery result coordination failed");
            }
        } else {
            self.apply_webhook_delivery_results_local(results);
        }
    }

    fn apply_webhook_delivery_results_local(&mut self, results: Vec<WebhookSendResult>) {
        let mut candidate = self.collab.clone();
        if WebhookService::apply_delivery_results(&mut candidate, results) {
            WebhookService::prune_deliveries(&mut candidate);
            self.commit_outbox_candidate(candidate);
        }
    }

    /// Synchronous convenience wrapper used by tests and the manual retry
    /// route. The production worker uses the split prepare/send/apply cycle.
    pub fn process_webhook_deliveries(&mut self) {
        let sender = self.webhook_sender();
        let jobs = self.prepare_webhook_deliveries();
        let results = jobs
            .into_iter()
            .map(|job| job.send(sender.as_ref()))
            .collect();
        self.apply_webhook_delivery_results(results);
    }

    /// Schedule an immediate retry of every non-delivered, non-dead-lettered
    /// delivery. The worker performs the send on its next tick; the method
    /// itself performs no network I/O under the workspace lock.
    pub fn retry_webhook_deliveries(&mut self) -> WebhookRetryOutcome {
        if self.has_cluster() {
            match self.with_cluster_guard(|server| Ok(server.retry_webhook_deliveries_local())) {
                Ok(outcome) => outcome,
                Err(error) => {
                    tracing::warn!(%error, "webhook retry coordination failed");
                    self.webhooks.set_outbox_durable(false);
                    WebhookRetryOutcome::PersistenceFailed
                }
            }
        } else {
            self.retry_webhook_deliveries_local()
        }
    }

    fn retry_webhook_deliveries_local(&mut self) -> WebhookRetryOutcome {
        let previous = self.collab.clone();
        let mut candidate = previous.clone();
        WebhookService::retry_pending(&mut candidate);
        if candidate == previous {
            self.webhooks.set_outbox_durable(true);
            return WebhookRetryOutcome::Unchanged;
        }
        Self::advance_collab_generation(previous.version, &mut candidate);
        let event = self.access_changed_event("webhook retry scheduled");
        match self.commit_collab_candidate(candidate.clone(), event) {
            Ok(()) => {
                self.webhooks.set_outbox_durable(true);
                WebhookRetryOutcome::Confirmed
            }
            Err(error) => {
                eprintln!("webhook persistence error: {error}");
                if !self.reconcile_collab_from_store() {
                    self.webhooks.set_outbox_durable(false);
                    return WebhookRetryOutcome::Unconfirmed;
                }
                if self.collab == candidate {
                    self.webhooks.set_outbox_durable(true);
                    WebhookRetryOutcome::Confirmed
                } else {
                    self.webhooks.set_outbox_durable(true);
                    WebhookRetryOutcome::PersistenceFailed
                }
            }
        }
    }

    /// Commit a candidate outbox only after durable success. A failure leaves
    /// the previous in-memory outbox intact and marks it non-durable so the
    /// worker does not send records a restart would not replay.
    fn commit_outbox_candidate(&mut self, candidate: CollabState) -> bool {
        let event = self.access_changed_event("webhook outbox changed");
        match self.commit_collab_candidate(candidate, event) {
            Ok(()) => {
                self.webhooks.set_outbox_durable(true);
                true
            }
            Err(error) => {
                self.webhooks.set_outbox_durable(false);
                eprintln!("webhook persistence error: {error}");
                false
            }
        }
    }

    /// Persist the current outbox. Kept for callers that queue events in
    /// memory before the next worker tick.
    fn persist_outbox(&mut self) -> bool {
        match self.persist_collab() {
            Ok(()) => {
                self.webhooks.set_outbox_durable(true);
                true
            }
            Err(error) => {
                self.webhooks.set_outbox_durable(false);
                eprintln!("webhook persistence error: {error}");
                false
            }
        }
    }

    pub(in crate::server) fn handle_v2_webhook(
        &mut self,
        request: &ApiRequest,
        path: &str,
        request_id: &str,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path == "/api/v2/webhooks" && request.method == Method::Get {
            let subscriptions: Vec<WebhookSubscriptionDto> = self
                .collab
                .webhooks
                .iter()
                .map(WebhookSubscriptionDto::from)
                .collect();
            return ok(json(200, Envelope::ok(subscriptions)));
        }
        if path == "/api/v2/webhooks" && request.method == Method::Post {
            let input = match parse_body::<WebhookSubscriptionInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            return match self.create_webhook(input) {
                Ok(subscription) => ok(json(
                    201,
                    Envelope::ok(WebhookCreatedDto::from(subscription)),
                )),
                Err(message) => fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    message,
                    request_id,
                    None,
                )),
            };
        }
        if path == "/api/v2/webhook_deliveries" && request.method == Method::Get {
            return ok(json(
                200,
                Envelope::ok(self.collab.webhook_deliveries.clone()),
            ));
        }
        if path == "/api/v2/webhook_deliveries/retry" && request.method == Method::Post {
            // The request pipeline already holds the workspace lease and has
            // reloaded authoritative state; do not re-acquire it (spec-453).
            return match self.retry_webhook_deliveries_local() {
                WebhookRetryOutcome::Confirmed | WebhookRetryOutcome::Unchanged => ok(json(
                    200,
                    Envelope::ok(self.collab.webhook_deliveries.clone()),
                )),
                WebhookRetryOutcome::PersistenceFailed => fail(v2_error(
                    503,
                    CODE_SERVICE_UNAVAILABLE,
                    "Webhook retry was not persisted; the delivery schedule is unchanged.",
                    request_id,
                    Some(serde_json::json!({
                        "retry_guidance": ["Read the delivery list to confirm the schedule before retrying."]
                    })),
                )),
                WebhookRetryOutcome::Unconfirmed => fail(v2_error(
                    503,
                    CODE_SERVICE_UNAVAILABLE,
                    "Webhook retry persistence outcome is unconfirmed; read the delivery list before retrying.",
                    request_id,
                    Some(serde_json::json!({
                        "retry_guidance": ["Read the delivery list to confirm the authoritative schedule before retrying."]
                    })),
                )),
            };
        }
        if path == "/api/v2/webhook_deliveries/dead_letters" && request.method == Method::Get {
            return ok(json(200, Envelope::ok(self.dead_letter_deliveries())));
        }
        if path == "/api/v2/webhook_deliveries/requeue" && request.method == Method::Post {
            let input = match parse_body::<WebhookRequeueInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            return match self.requeue_webhook_delivery(&input.id) {
                Ok(delivery) => ok(json(200, Envelope::ok(delivery))),
                Err(message) => fail(v2_error(404, CODE_NOT_FOUND, message, request_id, None)),
            };
        }
        let Some(rest) = path.strip_prefix("/api/v2/webhooks/") else {
            return Ok(None);
        };
        if let Some(id) = rest.strip_suffix("/verify") {
            if request.method != Method::Post || id.is_empty() {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "webhook not found",
                    request_id,
                    None,
                ));
            }
            let input = match parse_body::<WebhookVerificationInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            return match self.verify_webhook(id, &input.verification_token) {
                Ok(()) => ok(json(200, Envelope::ok("verified".to_string()))),
                Err(message) => fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    message,
                    request_id,
                    None,
                )),
            };
        }
        if request.method == Method::Delete && !rest.is_empty() && !rest.contains('/') {
            return match self.delete_webhook(rest) {
                Ok(()) => ok(json(200, Envelope::ok("deleted".to_string()))),
                Err(message) => fail(v2_error(404, CODE_NOT_FOUND, message, request_id, None)),
            };
        }
        Ok(None)
    }
}

fn backoff_time(attempts: u8) -> String {
    let seconds = 2u64.saturating_pow(attempts as u32).min(3600);
    crate::model::format_timestamp_rfc3339(
        jiff::Timestamp::now() + std::time::Duration::from_secs(seconds),
    )
}
