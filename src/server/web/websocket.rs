use super::http::plain_error;
use super::*;
use crate::lock::LockExt;
use crate::server::realtime::Awareness;

/// Upper bound for one WebSocket client text frame. A CRDT update larger than
/// this is rejected before JSON parsing or base64 decoding.
const MAX_WS_MESSAGE_BYTES: usize = 1024 * 1024;

pub(super) async fn ws_handler(
    State(state): State<AppState>,
    Path(workspace_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(parse_bearer)
        .map(str::to_string);
    let ticket = query.get("ticket").cloned();
    if token.is_none() && ticket.is_none() {
        return plain_error(StatusCode::UNAUTHORIZED, "missing token or ticket");
    }
    let since = query
        .get("since")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let server = Arc::clone(&state.server);
    let requested_workspace = workspace_id.clone();
    let token_for_task = token.clone();
    let ticket_for_task = ticket.clone();
    let prepared = tokio::task::spawn_blocking(move || -> Result<_, Response> {
        let mut server = server.lock_or_log();
        if server.has_cluster()
            && let Err(error) = server
                .ensure_cluster_projection_current()
                .and_then(|()| server.require_current_cluster_events())
        {
            return Err(plain_error(
                StatusCode::SERVICE_UNAVAILABLE,
                &error.to_string(),
            ));
        }
        if server.workspace.settings.id != requested_workspace {
            return Err(plain_error(StatusCode::NOT_FOUND, "workspace not found"));
        }
        let connection = match (token_for_task.as_deref(), ticket_for_task.as_deref()) {
            (Some(token), _) => server.connection_for_token(token),
            (None, Some(ticket)) => server.redeem_realtime_ticket(ticket, &requested_workspace),
            _ => None,
        };
        let Some(connection) = connection else {
            return Err(plain_error(
                StatusCode::UNAUTHORIZED,
                "invalid token or ticket",
            ));
        };
        let member_name = server
            .collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id)
            .map(|member| member.name.clone())
            .unwrap_or_else(|| connection.member_id.clone());
        let backlog = server
            .collab
            .changes
            .iter()
            .filter(|change| change.seq > since)
            .filter(|change| server.change_visible(&connection, &change.page_id))
            .cloned()
            .collect::<Vec<_>>();
        let seq = server.collab.next_seq.saturating_sub(1);
        let reset_required = server
            .collab
            .changes
            .front()
            .is_some_and(|change| since.saturating_add(1) < change.seq);
        let backlog = if reset_required { Vec::new() } else { backlog };
        Ok((
            connection,
            server.realtime(),
            backlog,
            seq,
            member_name,
            reset_required,
        ))
    })
    .await;
    let (connection, hub, backlog, seq, member_name, reset_required) = match prepared {
        Ok(Ok(prepared)) => prepared,
        Ok(Err(response)) => return response,
        Err(error) => {
            tracing::error!(%error, "websocket handshake task failed");
            return plain_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "the request could not be completed",
            );
        }
    };
    let ws = ws
        .max_message_size(MAX_WS_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_MESSAGE_BYTES);
    let server = Arc::clone(&state.server);
    ws.on_upgrade(move |socket| {
        websocket_session(
            socket,
            server,
            connection,
            hub,
            backlog,
            seq,
            workspace_id,
            member_name,
            reset_required,
        )
    })
}

#[allow(clippy::too_many_arguments)]
async fn websocket_session(
    mut socket: WebSocket,
    server: Arc<Mutex<WorkspaceServer>>,
    mut connection: Connection,
    hub: RealtimeHub,
    backlog: Vec<Change>,
    seq: u64,
    workspace_id: String,
    member_name: String,
    reset_required: bool,
) {
    let session_id = format!("ws-{}", uuid::Uuid::new_v4());
    let mut budget = crate::server::MessageBudget::new(120, std::time::Duration::from_secs(10));
    let mut receiver = hub.subscribe();
    let presence_name = member_name.clone();
    hub.join(PresenceMember {
        session_id: session_id.clone(),
        member_id: connection.member_id.clone(),
        name: presence_name,
        state: "active".to_string(),
    });
    if !send_json(
        &mut socket,
        &ServerMessage::Ready {
            workspace_id,
            session_id: session_id.clone(),
            seq,
            reset_required,
        },
    )
    .await
    {
        hub.leave(&session_id);
        return;
    }
    for change in backlog {
        if !send_json(&mut socket, &ServerMessage::Change { change }).await {
            hub.leave(&session_id);
            return;
        }
    }
    loop {
        tokio::select! {
            event = receiver.recv() => match event {
                Ok(message) => {
                    if !refresh_connection(&server, &mut connection).await {
                        break;
                    }
                    let Some(message) = message_visible(&server, &connection, message).await else {
                        continue;
                    };
                    if !send_json(&mut socket, &message).await {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    let _ = send_json(
                        &mut socket,
                        &ServerMessage::Resync {
                            reason: format!("{skipped} messages were dropped; reload the workspace"),
                        },
                    )
                    .await;
                    break;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = tokio::time::timeout(std::time::Duration::from_secs(120), socket.recv()) => match incoming {
                Err(_) => break,
                Ok(incoming) => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if !refresh_connection(&server, &mut connection).await {
                        break;
                    }
                    if !budget.allow(std::time::Instant::now()) {
                        let _ = send_error(
                            &mut socket,
                            "rate_limited",
                            "too many websocket messages; reconnect after a pause",
                        )
                        .await;
                        break;
                    }
                    if text.len() > MAX_WS_MESSAGE_BYTES {
                        if !send_error(&mut socket, "message_too_large", "websocket message is too large").await {
                            break;
                        }
                        continue;
                    }
                    match serde_json::from_str::<ClientMessage>(text.as_str()) {
                        Ok(ClientMessage::Ping) => {
                            if !send_json(&mut socket, &ServerMessage::Pong).await {
                                break;
                            }
                        }
                        Ok(ClientMessage::CrdtSync {
                            page_id,
                            state_vector,
                            generation,
                        }) => {
                            if !handle_crdt_sync(
                                &mut socket,
                                &server,
                                &connection,
                                page_id,
                                state_vector,
                                generation,
                            )
                            .await
                            {
                                break;
                            }
                        }
                        Ok(ClientMessage::CrdtUpdate {
                            page_id,
                            update,
                            generation,
                        }) => {
                            if !handle_crdt_update(
                                &mut socket,
                                &server,
                                &hub,
                                &connection,
                                page_id,
                                update,
                                generation,
                            )
                            .await
                            {
                                break;
                            }
                        }
                        Ok(ClientMessage::Awareness { mut awareness }) => {
                            awareness.session_id = session_id.clone();
                            // Identity always comes from the authenticated
                            // session, never from the client payload
                            // (spec-140).
                            awareness.member_id = connection.member_id.clone();
                            awareness.name = member_name.clone();
                            match validate_awareness(&server, &connection, &awareness).await {
                                Ok(()) => hub.update_awareness(awareness),
                                Err(reason) => {
                                    if !send_error(&mut socket, "awareness_rejected", reason).await {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(_) => {}
                    }
                }
                Some(Ok(Message::Ping(payload))) => {
                    if socket.send(Message::Pong(payload)).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(_)) => break,
                },
            },
        }
    }
    hub.leave(&session_id);
    let presence_server = Arc::clone(&server);
    let presence_session = session_id.clone();
    let _ = tokio::task::spawn_blocking(move || {
        presence_server
            .lock_or_log()
            .publish_presence_left(&presence_session);
    })
    .await;
}

/// Pull cross-node events/state and re-resolve this socket's connection so
/// capability changes (for example Member demoted to Guest) and revocations
/// apply to existing sockets immediately. Event-bus failures fail closed.
async fn refresh_connection(
    server: &Arc<Mutex<WorkspaceServer>>,
    connection: &mut Connection,
) -> bool {
    let token = connection.token.clone();
    let shared = Arc::clone(server);
    let current = tokio::task::spawn_blocking(move || {
        let mut guard = shared.lock_or_log();
        if guard.has_cluster()
            && guard
                .require_current_cluster_events()
                .and_then(|()| guard.ensure_cluster_projection_current())
                .is_err()
        {
            return None;
        }
        guard.connection_for_token(&token)
    })
    .await
    .ok()
    .flatten();
    match current {
        Some(current) => {
            *connection = current;
            true
        }
        None => false,
    }
}

async fn send_json(socket: &mut WebSocket, message: &ServerMessage) -> bool {
    let Ok(text) = serde_json::to_string(message) else {
        return false;
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

async fn send_error(socket: &mut WebSocket, code: &str, message: impl Into<String>) -> bool {
    send_json(
        socket,
        &ServerMessage::Error {
            code: code.to_string(),
            message: message.into(),
        },
    )
    .await
}

async fn handle_crdt_sync(
    socket: &mut WebSocket,
    server: &Arc<Mutex<WorkspaceServer>>,
    connection: &Connection,
    page_id: String,
    state_vector: Option<String>,
    generation: Option<u64>,
) -> bool {
    let state_vector = match state_vector {
        Some(value) => match BASE64.decode(value) {
            Ok(bytes) => Some(bytes),
            Err(error) => return send_error(socket, "crdt_error", error.to_string()).await,
        },
        None => None,
    };
    let result = {
        let server = Arc::clone(server);
        let connection = connection.clone();
        let page_id = page_id.clone();
        let state_vector = state_vector.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = server.lock_or_log();
            guard
                .cluster_crdt_sync_authorized_with_generation(
                    &connection,
                    &page_id,
                    state_vector.as_deref(),
                    generation,
                )
                .map_err(|error| error.to_string())
        })
        .await
        .unwrap_or_else(|_| Err("crdt sync task failed".to_string()))
    };
    match result {
        Ok(outcome) => {
            send_json(
                socket,
                &ServerMessage::CrdtSync {
                    page_id,
                    update: BASE64.encode(outcome.update),
                    state_vector: BASE64.encode(outcome.state_vector),
                    generation: outcome.generation,
                    reset_required: outcome.reset_required,
                },
            )
            .await
        }
        Err(error) => send_error(socket, "crdt_error", error).await,
    }
}

async fn handle_crdt_update(
    socket: &mut WebSocket,
    server: &Arc<Mutex<WorkspaceServer>>,
    hub: &RealtimeHub,
    connection: &Connection,
    page_id: String,
    update: String,
    generation: Option<u64>,
) -> bool {
    let update = match BASE64.decode(update) {
        Ok(bytes) => bytes,
        Err(error) => return send_error(socket, "crdt_error", error.to_string()).await,
    };
    let result = {
        let server = Arc::clone(server);
        let connection = connection.clone();
        let page_id = page_id.clone();
        let update = update.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = server.lock_or_log();
            guard
                .cluster_apply_crdt_update_authorized_with_generation(
                    &connection,
                    &page_id,
                    &update,
                    &connection.member_id,
                    generation,
                )
                .map_err(|error| error.to_string())
        })
        .await
        .unwrap_or_else(|_| Err("crdt update task failed".to_string()))
    };
    match result {
        Ok(outcome) => {
            if !outcome.reset_required {
                hub.publish_crdt_update(&page_id, &outcome.update);
            }
            true
        }
        Err(error) => send_error(socket, "crdt_error", error).await,
    }
}

/// One broadcast message projected for one connection.
///
/// Awareness is filtered entry by entry so one unreadable cursor cannot drop
/// the whole batch, and no entry leaks a page the member cannot read
/// (spec-140).
async fn message_visible(
    server: &Arc<Mutex<WorkspaceServer>>,
    connection: &Connection,
    message: ServerMessage,
) -> Option<ServerMessage> {
    let shared = Arc::clone(server);
    let connection = connection.clone();
    tokio::task::spawn_blocking(move || {
        let visible =
            |guard: &WorkspaceServer, page_id: &str| guard.change_visible(&connection, page_id);
        let page_id = match &message {
            ServerMessage::CommentCreated { actor, page_id, .. } => {
                let guard = shared.lock_or_log();
                return (actor != &connection.member_id
                    && guard.can_read_page(&connection, page_id))
                .then_some(message);
            }
            ServerMessage::Change { change } => Some(change.page_id.as_str()),
            ServerMessage::CrdtUpdate { page_id, .. }
            | ServerMessage::CrdtSync { page_id, .. }
            | ServerMessage::CrdtReset { page_id, .. } => Some(page_id.as_str()),
            ServerMessage::Awareness { .. } => {
                let guard = shared.lock_or_log();
                let ServerMessage::Awareness { members } = message else {
                    return None;
                };
                let members: Vec<_> = members
                    .into_iter()
                    .filter(|awareness| guard.can_read_page(&connection, &awareness.page_id))
                    .collect();
                return (!members.is_empty()).then_some(ServerMessage::Awareness { members });
            }
            ServerMessage::AwarenessDelta { .. } => {
                let guard = shared.lock_or_log();
                let ServerMessage::AwarenessDelta { updated, removed } = message else {
                    return None;
                };
                let updated: Vec<_> = updated
                    .into_iter()
                    .filter(|awareness| guard.can_read_page(&connection, &awareness.page_id))
                    .collect();
                return (!updated.is_empty() || !removed.is_empty())
                    .then_some(ServerMessage::AwarenessDelta { updated, removed });
            }
            ServerMessage::Ready { .. }
            | ServerMessage::Resync { .. }
            | ServerMessage::Presence { .. }
            | ServerMessage::Pong
            | ServerMessage::Error { .. } => return Some(message),
        };
        let Some(page_id) = page_id else {
            return Some(message);
        };
        let guard = shared.lock_or_log();
        visible(&guard, page_id).then_some(message)
    })
    .await
    .ok()
    .flatten()
}

/// Validate one awareness update against the authenticated session and the
/// page tree before it reaches the hub (spec-140).
async fn validate_awareness(
    server: &Arc<Mutex<WorkspaceServer>>,
    connection: &Connection,
    awareness: &Awareness,
) -> Result<(), String> {
    let shared = Arc::clone(server);
    let connection = connection.clone();
    let awareness = awareness.clone();
    tokio::task::spawn_blocking(move || {
        let guard = shared.lock_or_log();
        if !guard.can_read_page(&connection, &awareness.page_id) {
            return Err("read access to this page is not allowed".to_string());
        }
        if guard.workspace.page(&awareness.page_id).is_none() {
            return Err("page not found".to_string());
        }
        if guard
            .workspace
            .page_id_for_block(&awareness.block_id)
            .as_deref()
            != Some(awareness.page_id.as_str())
        {
            return Err("block does not belong to the page".to_string());
        }
        let Some(block) = guard.workspace.block(&awareness.block_id) else {
            return Err("block not found".to_string());
        };
        let length = block.text.chars().count();
        if awareness.index > length {
            return Err("cursor index is outside the block".to_string());
        }
        if let Some(end) = awareness.selection_end
            && end > length
        {
            return Err("selection end is outside the block".to_string());
        }
        Ok(())
    })
    .await
    .unwrap_or_else(|error| Err(format!("awareness validation failed: {error}")))
}
