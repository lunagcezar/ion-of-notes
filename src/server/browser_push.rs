//! Opt-in Web Push for the installed or browser-hosted workspace.

use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::auth::{BrowserSubscription, hash_token, session_is_expired};
use crate::collab::Access;
use crate::lock::LockExt;
use crate::model::CommentDto;

use super::contract::{
    CODE_CONFLICT, CODE_INTERNAL, CODE_UNAUTHORIZED, CODE_VALIDATION_ERROR, ConnectionKind,
};
use super::response::{json, parse_body, v2_error};
use super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};

pub(super) struct BrowserPush {
    public_key: String,
    jobs: SyncSender<(String, String)>,
}

impl WorkspaceServer {
    /// Connect a browser-push worker to the comment notification queue.
    pub fn set_browser_push_queue(
        &mut self,
        public_key: String,
        jobs: SyncSender<(String, String)>,
    ) {
        self.browser_push = Some(BrowserPush { public_key, jobs });
    }
    pub(in crate::server) fn handle_browser_push(
        &mut self,
        request: &ApiRequest,
        connection: &Connection,
        request_id: &str,
    ) -> ApiResponse {
        let error = |status, code, message: &str| v2_error(status, code, message, request_id, None);
        if connection.kind != ConnectionKind::Session {
            return error(401, CODE_UNAUTHORIZED, "Sign in to manage browser push.");
        }
        let session = hash_token(&connection.token);
        match request.method {
            Method::Get => json(
                200,
                Envelope::ok(serde_json::json!({
                    "public_key": self.browser_push.as_ref().map(|push| &push.public_key),
                })),
            ),
            Method::Post => {
                let Ok(subscription) = parse_body::<webpush::Subscription>(request) else {
                    return error(400, CODE_VALIDATION_ERROR, "Invalid browser subscription.");
                };
                if !allowed_endpoint(&subscription.endpoint) || subscription.validate().is_err() {
                    return error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "Unsupported subscription endpoint or keys.",
                    );
                }
                if self.browser_push.is_none() {
                    return error(
                        409,
                        CODE_CONFLICT,
                        "Browser push is not configured on this server.",
                    );
                }
                let mut collab = self.collab.clone();
                let key = hash_token(&subscription.endpoint);
                collab
                    .browser_subscriptions
                    .retain(|endpoint, saved| endpoint == &key || saved.session != session);
                let count = collab
                    .browser_subscriptions
                    .values()
                    .filter(|saved| saved.member == connection.member_id)
                    .count();
                if !collab.browser_subscriptions.contains_key(&key) && count >= 16 {
                    collab.browser_subscriptions.retain(|_, saved| {
                        saved.member != connection.member_id || self.push_session_active(saved)
                    });
                    if collab
                        .browser_subscriptions
                        .values()
                        .filter(|saved| saved.member == connection.member_id)
                        .count()
                        >= 16
                    {
                        return error(
                            409,
                            CODE_CONFLICT,
                            "Remove a browser session before adding another.",
                        );
                    }
                }
                collab.browser_subscriptions.insert(
                    key,
                    BrowserSubscription {
                        member: connection.member_id.clone(),
                        session,
                        subscription,
                    },
                );
                self.save_push_subscriptions(collab, request_id)
            }
            Method::Delete => {
                let mut collab = self.collab.clone();
                collab
                    .browser_subscriptions
                    .retain(|_, saved| saved.session != session);
                self.save_push_subscriptions(collab, request_id)
            }
            _ => error(404, super::contract::CODE_NOT_FOUND, "Unknown push route."),
        }
    }

    fn save_push_subscriptions(
        &mut self,
        collab: crate::collab::CollabState,
        request_id: &str,
    ) -> ApiResponse {
        let event = self.access_changed_event("browser push subscriptions changed");
        if self.commit_collab_candidate(collab, event).is_err() {
            return v2_error(
                500,
                CODE_INTERNAL,
                "Could not save browser subscriptions.",
                request_id,
                None,
            );
        }
        json(200, Envelope::ok("browser_push_saved"))
    }

    fn remove_expired_browser_subscription(
        &mut self,
        id: &str,
        saved: &BrowserSubscription,
    ) -> std::io::Result<()> {
        let id = id.to_string();
        let saved = saved.clone();
        self.with_cluster_guard(move |server| {
            if server.collab.browser_subscriptions.get(&id) != Some(&saved) {
                return Ok(());
            }
            let mut collab = server.collab.clone();
            collab.browser_subscriptions.remove(&id);
            let event = server.access_changed_event("browser push subscription removed");
            server.commit_collab_candidate(collab, event)
        })
    }

    fn push_session_active(&self, saved: &BrowserSubscription) -> bool {
        self.auth
            .find_session(&saved.session)
            .ok()
            .flatten()
            .is_some_and(|session| {
                session.member_id == saved.member && !session_is_expired(&session)
            })
    }

    pub(in crate::server) fn enqueue_comment_push(&self, page: &str, comment: &CommentDto) {
        let Some(push) = &self.browser_push else {
            return;
        };
        let recipients = self.comment_recipients(comment);
        for (id, saved) in &self.collab.browser_subscriptions {
            if recipients.contains(saved.member.as_str())
                && self.member_page_access(&saved.member, page) != Access::None
                && push.jobs.try_send((id.clone(), page.to_string())).is_err()
            {
                tracing::warn!("browser push queue is full or stopped");
                break;
            }
        }
    }
}

fn allowed_endpoint(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    value.len() <= 4096
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && url.host_str().is_some_and(|host| {
            matches!(
                host,
                "updates.push.services.mozilla.com" | "web.push.apple.com"
            ) || (host == "fcm.googleapis.com" && url.path().starts_with("/fcm/send/"))
                || host.ends_with(".notify.windows.com")
        })
}

pub(super) fn configure(server: &Arc<Mutex<WorkspaceServer>>) {
    if !server.lock_or_log().requires_auth() {
        return;
    }
    let Some(key_file) = std::env::var_os("ION_OF_NOTES_VAPID_KEY_FILE") else {
        return;
    };
    let config = std::env::var("ION_OF_NOTES_VAPID_SUBJECT")
        .ok()
        .and_then(|subject| {
            let key = crate::auth::read_password_file(std::path::Path::new(&key_file))
                .ok()?
                .parse()
                .ok()?;
            webpush::Client::new(key, subject).ok()
        });
    let Some(client) = config else {
        tracing::warn!("browser push configuration is invalid");
        return;
    };
    let public_key = client.public_key().to_string();
    let client = client
        .with_ttl(Duration::from_secs(3600))
        .with_topic("workspace-comment");
    let (jobs, receiver) = mpsc::sync_channel::<(String, String)>(64);
    let workspace = Arc::downgrade(server);
    let worker = std::thread::Builder::new()
        .name("ion-browser-push".into())
        .spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(8)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .into();
            for (id, page) in receiver {
                let Some(server) = workspace.upgrade() else {
                    break;
                };
                let saved = {
                    let server = server.lock_or_log();
                    server
                        .collab
                        .browser_subscriptions
                        .get(&id)
                        .filter(|saved| {
                            server.push_session_active(saved)
                                && server.member_page_access(&saved.member, &page) != Access::None
                        })
                        .cloned()
                };
                let Some(saved) = saved else {
                    continue;
                };
                if !allowed_endpoint(&saved.subscription.endpoint) {
                    continue;
                }
                let status = client
                    .request(&saved.subscription, b"{}")
                    .ok()
                    .and_then(|request| agent.run(request).ok())
                    .map(|response| response.status().as_u16());
                match status {
                    Some(404 | 410) => {
                        let (cluster, workspace_id) = {
                            let guard = server.lock_or_log();
                            (
                                guard.cluster_wiring(),
                                guard.workspace.settings.id.clone(),
                            )
                        };
                        let lease = if let Some(cluster) = &cluster {
                            let now_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|duration| duration.as_millis() as u64)
                                .unwrap_or(0);
                            let job = format!("browser-push:{workspace_id}:{id}");
                            match cluster.claim_worker(&job, now_ms, 60_000) {
                                Ok(Some(lease)) => Some(lease),
                                Ok(None) => continue,
                                Err(error) => {
                                    tracing::warn!(%error, subscription = %id, "browser push worker lease claim failed");
                                    continue;
                                }
                            }
                        } else {
                            None
                        };
                        let result = server
                            .lock_or_log()
                            .remove_expired_browser_subscription(&id, &saved);
                        if let (Some(cluster), Some(lease)) = (&cluster, &lease)
                            && let Err(error) = cluster.release_worker(lease)
                        {
                            tracing::warn!(%error, subscription = %id, "browser push worker lease release failed");
                        }
                        match result {
                            Ok(()) => {
                                tracing::debug!(subscription = %id, "expired browser push removed");
                            }
                            Err(error) => {
                                tracing::warn!(%error, subscription = %id, "expired browser push cleanup failed");
                            }
                        }
                    }
                    Some(200..=299) => {}
                    _ => tracing::debug!("browser push delivery was not accepted"),
                }
            }
        });
    if worker.is_ok() {
        server
            .lock_or_log()
            .set_browser_push_queue(public_key, jobs);
    }
}
