//! Real-time WebSocket change feed and presence tests (spec-040).

mod common;

use futures_util::{SinkExt, StreamExt};
use ion_of_notes::collab::{Change, ChangeOp, realtime_contract};
use ion_of_notes::model::{Page, Workspace};
use ion_of_notes::server::realtime::{
    Awareness, ClientMessage, PresenceMember, RealtimeHub, ServerMessage,
};
use ion_of_notes::server::web::{router, router_with_server};
use ion_of_notes::server::{MessageBudget, Method, RequestTransport, WorkspaceServer};
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn connect_owner(
    url: &str,
) -> Result<
    (
        Socket,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    tokio_tungstenite::tungstenite::Error,
> {
    let mut request = url.into_client_request()?;
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_static("Bearer owner-token"),
    );
    connect_async(request).await
}

fn workspace() -> Workspace {
    Workspace::seed("realtime-tests")
}

async fn start_server(server: WorkspaceServer) -> (String, String, JoinHandle<()>) {
    let workspace_id = server.workspace.settings.id.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(server);
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("ws://{addr}"), workspace_id, handle)
}

async fn start_shared(server: Arc<Mutex<WorkspaceServer>>) -> (String, String, JoinHandle<()>) {
    let workspace_id = server.lock().unwrap().workspace.settings.id.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router_with_server(server);
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("ws://{addr}"), workspace_id, handle)
}

async fn next_message(socket: &mut Socket) -> ServerMessage {
    loop {
        let message = socket
            .next()
            .await
            .expect("socket closed")
            .expect("socket error");
        match message {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str()).expect("server message");
            }
            Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_) => {}
            Message::Close(_) => panic!("socket closed"),
        }
    }
}

async fn next_of<F>(socket: &mut Socket, matches: F) -> ServerMessage
where
    F: Fn(&ServerMessage) -> bool,
{
    for _ in 0..20 {
        let message = next_message(socket).await;
        if matches(&message) {
            return message;
        }
    }
    panic!("expected message was not received");
}

#[tokio::test]
async fn guest_with_edit_share_cannot_write_over_websocket_or_http() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, hash_password};
    use ion_of_notes::collab::{Access, CollabState, Member, Role, Share};
    use ion_of_notes::model::now_iso;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Envelope, RequestTransport};
    use ion_of_notes::store::{NoCollabStore, NoStore};
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    fn login(server: &mut WorkspaceServer, email: &str) -> String {
        let body = serde_json::json!({ "email": email, "password": "secret" }).to_string();
        let request = ApiRequest::new(Method::Post, "/api/v2/auth/login", Some(body))
            .with_header("ion-of-notes-version", API_VERSION);
        let response = server.handle(&request);
        assert_eq!(response.status, 200, "{}", response.body);
        let envelope: Envelope<ion_of_notes::auth::SessionResponse> =
            serde_json::from_str(&response.body).expect("envelope");
        envelope.data.expect("session").token
    }

    fn v2(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
        ApiRequest::new(method, path, body)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", format!("Bearer {token}"))
    }

    let mut collab = CollabState::new();
    collab.members.push(Member::new(
        "m-member",
        "Morgan Member",
        "member@workspace.local",
        Role::Member,
    ));
    collab.shares.clear();
    collab.shares.push(Share {
        page_id: "p-home".into(),
        subject: "m-member".into(),
        access: Access::Edit,
    });
    collab.shares.push(Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::Edit,
    });
    let store = MemoryAuthStore::default();
    for member in &collab.members {
        store
            .upsert_account(&Account {
                id: format!("account-{}", member.id),
                member_id: member.id.clone(),
                email: member.email.to_lowercase(),
                password_hash: hash_password("secret").expect("hash"),
                created_at: now_iso(),
            })
            .expect("account");
    }
    let mut server =
        WorkspaceServer::with_stores_and_auth(workspace(), collab, NoStore, NoCollabStore, store);
    let guest = login(&mut server, "alex@workspace.local");
    let member = login(&mut server, "member@workspace.local");

    let original = server.workspace.page("p-home").unwrap().clone();
    let block_id = original.blocks[0].id.clone();
    let patch = server.handle(&v2(
        &guest,
        Method::Patch,
        "/api/v2/pages/p-home",
        Some(serde_json::to_string(&original).unwrap()),
    ));
    assert_eq!(patch.status, 403, "{}", patch.body);

    let server = Arc::new(Mutex::new(server));
    let (base, workspace_id, handle) = start_shared(Arc::clone(&server)).await;
    let connect = |token: String| {
        let url = format!("{base}/ws/workspace/{workspace_id}");
        async move {
            let mut request = url.into_client_request().expect("ws request");
            request.headers_mut().insert(
                "authorization",
                HeaderValue::from_str(&format!("Bearer {token}")).expect("header"),
            );
            connect_async(request).await.expect("connect").0
        }
    };
    let crdt_update = |seed: &[u8], text: &str| {
        let doc = Doc::new();
        {
            let mut txn = doc.transact_mut();
            txn.apply_update(Update::decode_v1(seed).expect("seed update"))
                .expect("apply seed");
        }
        let text_ref = format!("block:{block_id}");
        let length = doc
            .get_or_insert_text(text_ref.clone())
            .get_string(&doc.transact())
            .len();
        let block = doc.get_or_insert_text(text_ref);
        let mut txn = doc.transact_mut();
        block.insert(&mut txn, length as u32, text);
        txn.encode_diff_v1(&StateVector::default())
    };

    let mut guest_socket = connect(guest).await;
    assert!(matches!(
        next_message(&mut guest_socket).await,
        ServerMessage::Ready { .. }
    ));
    guest_socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let seed = loop {
        if let ServerMessage::CrdtSync { update, .. } = next_message(&mut guest_socket).await {
            break BASE64.decode(update).expect("seed");
        }
    };
    let update = crdt_update(&seed, " guest");
    guest_socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: "p-home".into(),
                update: BASE64.encode(&update),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let rejected = loop {
        match next_message(&mut guest_socket).await {
            ServerMessage::Error { code, message } => break (code, message),
            ServerMessage::CrdtUpdate { .. } => panic!("guest write must be rejected"),
            _ => {}
        }
    };
    assert_eq!(rejected.0, "crdt_error");
    assert!(
        rejected.1.contains("update content capability"),
        "{}",
        rejected.1
    );
    assert!(
        !server
            .lock()
            .unwrap()
            .workspace
            .page("p-home")
            .unwrap()
            .blocks[0]
            .text
            .ends_with(" guest")
    );

    let mut member_socket = connect(member).await;
    assert!(matches!(
        next_message(&mut member_socket).await,
        ServerMessage::Ready { .. }
    ));
    member_socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let seed = loop {
        if let ServerMessage::CrdtSync { update, .. } = next_message(&mut member_socket).await {
            break BASE64.decode(update).expect("seed");
        }
    };
    let update = crdt_update(&seed, " member");
    member_socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: "p-home".into(),
                update: BASE64.encode(&update),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let accepted = loop {
        match next_message(&mut member_socket).await {
            ServerMessage::CrdtUpdate { .. } => break true,
            ServerMessage::Error { message, .. } => panic!("member update rejected: {message}"),
            _ => {}
        }
    };
    assert!(accepted);
    assert!(
        server
            .lock()
            .unwrap()
            .workspace
            .page("p-home")
            .unwrap()
            .blocks
            .iter()
            .find(|block| block.id == block_id)
            .unwrap()
            .text
            .ends_with(" member")
    );
    handle.abort();
}

#[tokio::test]
async fn demoted_member_existing_socket_loses_crdt_update_capability() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, hash_password};
    use ion_of_notes::collab::{Access, CollabState, Member, Role, Share};
    use ion_of_notes::model::now_iso;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Envelope, RequestTransport};
    use ion_of_notes::store::{NoCollabStore, NoStore};
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    fn login(server: &mut WorkspaceServer, email: &str) -> String {
        let body = serde_json::json!({ "email": email, "password": "secret" }).to_string();
        let request = ApiRequest::new(Method::Post, "/api/v2/auth/login", Some(body))
            .with_header("ion-of-notes-version", API_VERSION);
        let response = server.handle(&request);
        assert_eq!(response.status, 200, "{}", response.body);
        let envelope: Envelope<ion_of_notes::auth::SessionResponse> =
            serde_json::from_str(&response.body).expect("envelope");
        envelope.data.expect("session").token
    }

    fn v2(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
        ApiRequest::new(method, path, body)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", format!("Bearer {token}"))
    }

    let mut collab = CollabState::new();
    collab.members.push(Member::new(
        "m-member",
        "Morgan Member",
        "member@workspace.local",
        Role::Member,
    ));
    collab.shares.clear();
    collab.shares.push(Share {
        page_id: "p-home".into(),
        subject: "m-member".into(),
        access: Access::Edit,
    });
    let store = MemoryAuthStore::default();
    for member in &collab.members {
        store
            .upsert_account(&Account {
                id: format!("account-{}", member.id),
                member_id: member.id.clone(),
                email: member.email.to_lowercase(),
                password_hash: hash_password("secret").expect("hash"),
                created_at: now_iso(),
            })
            .expect("account");
    }
    let mut server =
        WorkspaceServer::with_stores_and_auth(workspace(), collab, NoStore, NoCollabStore, store);
    let owner = login(&mut server, "owner@workspace.local");
    let member = login(&mut server, "member@workspace.local");
    let block_id = server.workspace.page("p-home").unwrap().blocks[0]
        .id
        .clone();
    let server = Arc::new(Mutex::new(server));
    let (base, workspace_id, handle) = start_shared(Arc::clone(&server)).await;

    let mut request = format!("{base}/ws/workspace/{workspace_id}")
        .into_client_request()
        .expect("ws request");
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {member}")).expect("header"),
    );
    let (mut socket, _) = connect_async(request).await.expect("connect");
    assert!(matches!(
        next_message(&mut socket).await,
        ServerMessage::Ready { .. }
    ));
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let seed = loop {
        if let ServerMessage::CrdtSync { update, .. } = next_message(&mut socket).await {
            break BASE64.decode(update).expect("seed");
        }
    };
    let doc = Doc::new();
    {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(&seed).expect("seed update"))
            .expect("apply seed");
    }
    let length = doc
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&doc.transact())
        .len();
    let update = {
        let block = doc.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = doc.transact_mut();
        block.insert(&mut txn, length as u32, " demoted");
        txn.encode_diff_v1(&StateVector::default())
    };

    let demote = server.lock().unwrap().handle(&v2(
        &owner,
        Method::Patch,
        "/api/v2/members/m-member",
        Some(serde_json::json!({ "role": "Guest" }).to_string()),
    ));
    assert_eq!(demote.status, 200, "{}", demote.body);

    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: "p-home".into(),
                update: BASE64.encode(&update),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let rejected = loop {
        match next_message(&mut socket).await {
            ServerMessage::Error { code, message } => break (code, message),
            ServerMessage::CrdtUpdate { .. } => panic!("demoted guest write must be rejected"),
            _ => {}
        }
    };
    assert_eq!(rejected.0, "crdt_error");
    assert!(
        rejected.1.contains("update content capability"),
        "{}",
        rejected.1
    );
    let page = server
        .lock()
        .unwrap()
        .workspace
        .page("p-home")
        .unwrap()
        .clone();
    assert!(!page.blocks[0].text.ends_with(" demoted"));
    let http = server.lock().unwrap().handle(&v2(
        &member,
        Method::Patch,
        "/api/v2/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(http.status, 403, "{}", http.body);
    handle.abort();
}

#[test]
fn hub_broadcasts_changes_and_presence() {
    let hub = RealtimeHub::new(16);
    let mut receiver = hub.subscribe();

    hub.join(PresenceMember {
        session_id: "s1".to_string(),
        member_id: "m-owner".to_string(),
        name: "Workspace Owner".to_string(),
        state: "active".to_string(),
    });
    let presence = receiver.try_recv().expect("presence");
    match presence {
        ServerMessage::Presence { members } => {
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].session_id, "s1");
        }
        other => panic!("expected presence, got {other:?}"),
    }

    let change = Change {
        occurred_at: None,
        seq: 7,
        page_id: "p-home".to_string(),
        op: ChangeOp::Update,
        actor: "m-owner".to_string(),
    };
    hub.publish_change(change.clone());
    match receiver.try_recv().expect("change") {
        ServerMessage::Change { change: received } => assert_eq!(received, change),
        other => panic!("expected change, got {other:?}"),
    }

    hub.leave("s1");
    match receiver.try_recv().expect("leave") {
        ServerMessage::Presence { members } => assert!(members.is_empty()),
        other => panic!("expected presence, got {other:?}"),
    }
}

#[test]
fn hub_broadcasts_awareness() {
    let hub = RealtimeHub::new(16);
    let mut receiver = hub.subscribe();
    hub.update_awareness(Awareness {
        session_id: "s1".to_string(),
        member_id: "m-owner".to_string(),
        name: "Workspace Owner".to_string(),
        color: "#4C8BF5".to_string(),
        page_id: "p-home".to_string(),
        block_id: "p-home-b0".to_string(),
        index: 3,
        selection_end: Some(5),
    });
    match receiver.try_recv().expect("awareness") {
        ServerMessage::Awareness { members } => {
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].index, 3);
            assert_eq!(members[0].selection_end, Some(5));
        }
        other => panic!("expected awareness, got {other:?}"),
    }
    hub.leave("s1");
}

#[tokio::test]
async fn websocket_rejects_missing_tokens_and_wrong_workspaces() {
    let (base, workspace_id, handle) = start_server(WorkspaceServer::new(workspace())).await;

    let missing = connect_async(format!("{base}/ws/workspace/{workspace_id}")).await;
    match missing {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status().as_u16(), 401);
        }
        other => panic!("expected 401, got {other:?}"),
    }

    let wrong = connect_owner(&format!("{base}/ws/workspace/not-this-workspace")).await;
    match wrong {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status().as_u16(), 404);
        }
        other => panic!("expected 404, got {other:?}"),
    }

    handle.abort();
}

#[tokio::test]
async fn websocket_sends_ready_presence_and_pong() {
    let (base, workspace_id, handle) = start_server(WorkspaceServer::new(workspace())).await;
    let (mut socket, _) = connect_owner(&format!("{base}/ws/workspace/{workspace_id}"))
        .await
        .expect("connect");

    match next_message(&mut socket).await {
        ServerMessage::Ready {
            workspace_id: ready_id,
            session_id,
            seq,
            reset_required,
        } => {
            assert_eq!(ready_id, workspace_id);
            assert!(session_id.starts_with("ws-"));
            assert_eq!(seq, 0);
            assert!(!reset_required);
        }
        other => panic!("expected ready, got {other:?}"),
    }

    let presence = next_of(&mut socket, |message| {
        matches!(message, ServerMessage::Presence { .. })
    })
    .await;
    match presence {
        ServerMessage::Presence { members } => {
            assert!(members.iter().any(|member| member.member_id == "m-owner"));
        }
        other => panic!("expected presence, got {other:?}"),
    }

    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Ping).unwrap().into(),
        ))
        .await
        .expect("ping");
    let pong = next_of(&mut socket, |message| {
        matches!(message, ServerMessage::Pong)
    })
    .await;
    assert_eq!(pong, ServerMessage::Pong);

    handle.abort();
}

#[tokio::test]
async fn websocket_replays_backlog_after_a_cursor() {
    let mut server = WorkspaceServer::new(workspace());
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/pages",
        Some(common::page_draft_json("Backlog", None)),
    ));
    assert_eq!(response.status, 201);
    let page: Page = common::data(&response);

    let (base, workspace_id, handle) = start_server(server).await;
    let (mut socket, _) = connect_owner(&format!("{base}/ws/workspace/{workspace_id}?since=0"))
        .await
        .expect("connect");

    assert!(matches!(
        next_message(&mut socket).await,
        ServerMessage::Ready { .. }
    ));
    let change = next_of(&mut socket, |message| {
        matches!(message, ServerMessage::Change { .. })
    })
    .await;
    match change {
        ServerMessage::Change { change } => {
            assert_eq!(change.page_id, page.id);
            assert_eq!(change.op, ChangeOp::Create);
            assert_eq!(change.seq, 1);
        }
        other => panic!("expected change, got {other:?}"),
    }

    handle.abort();
}

#[tokio::test]
async fn websocket_receives_a_live_change_after_a_rest_write() {
    let shared = Arc::new(Mutex::new(WorkspaceServer::new(workspace())));
    let (base, workspace_id, handle) = start_shared(shared.clone()).await;
    let (mut socket, _) = connect_owner(&format!("{base}/ws/workspace/{workspace_id}"))
        .await
        .expect("connect");
    assert!(matches!(
        next_message(&mut socket).await,
        ServerMessage::Ready { .. }
    ));
    next_of(&mut socket, |message| {
        matches!(message, ServerMessage::Presence { .. })
    })
    .await;

    let response = shared.lock().unwrap().handle(&common::v2_request(
        Method::Post,
        "/api/v2/pages",
        Some(common::page_draft_json("Live", None)),
    ));
    assert_eq!(response.status, 201);
    let page: Page = common::data(&response);

    let change = next_of(&mut socket, |message| {
        matches!(message, ServerMessage::Change { .. })
    })
    .await;
    match change {
        ServerMessage::Change { change } => {
            assert_eq!(change.page_id, page.id);
            assert_eq!(change.op, ChangeOp::Create);
        }
        other => panic!("expected change, got {other:?}"),
    }

    handle.abort();
}

#[tokio::test]
async fn websocket_delivers_live_comment_notices_to_other_members() {
    use ion_of_notes::server::{Capability, Connection};
    let mut server = WorkspaceServer::new(workspace());
    server.register_connection(Connection::new(
        "comment-writer",
        "writer-token",
        "m-guest-1",
        server.workspace.settings.id.clone(),
        [Capability::InsertComments],
    ));
    let shared = Arc::new(Mutex::new(server));
    let (base, workspace_id, handle) = start_shared(shared.clone()).await;
    let (mut socket, _) = connect_owner(&format!("{base}/ws/workspace/{workspace_id}"))
        .await
        .expect("connect");
    assert!(matches!(
        next_message(&mut socket).await,
        ServerMessage::Ready { .. }
    ));
    let response = shared.lock().unwrap().handle(&common::v2_request_as(
        "writer-token",
        Method::Post,
        "/api/v2/comments",
        Some(
            serde_json::json!({
            "parent": { "type": "page_id", "page_id": "p-home" },
                "rich_text": [ion_of_notes::model::RichText::text("A comment")]
            })
            .to_string(),
        ),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let comment: ion_of_notes::model::CommentDto = common::data(&response);
    let message = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        next_of(&mut socket, |item| {
            matches!(item, ServerMessage::CommentCreated { .. })
        }),
    )
    .await
    .expect("receive live notice");
    assert_eq!(
        message,
        ServerMessage::CommentCreated {
            page_id: "p-home".into(),
            actor: "m-guest-1".into(),
            comment_id: comment.id,
        }
    );
    handle.abort();
}

#[test]
fn websocket_message_budget_refills_after_the_window() {
    use std::time::{Duration, Instant};
    let mut budget = MessageBudget::new(2, Duration::from_secs(10));
    let start = Instant::now();
    assert!(budget.allow(start));
    assert!(budget.allow(start));
    assert!(!budget.allow(start));
    assert!(budget.allow(start + Duration::from_secs(10)));
}

#[test]
fn realtime_contract_describes_the_running_socket() {
    let contract = realtime_contract();
    assert!(contract.channel.contains("/ws/workspace/"));
    assert!(contract.channel.contains("since="));
    assert!(contract.messages.contains(&"ready".to_string()));
    assert!(contract.messages.contains(&"change".to_string()));
    assert!(contract.messages.contains(&"presence".to_string()));
    assert!(contract.resume.contains("since"));
}

#[tokio::test]
async fn websocket_ticket_is_single_use_and_query_tokens_are_rejected() {
    let mut server = WorkspaceServer::new(workspace());
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/realtime/ticket",
        None,
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let body: serde_json::Value = common::data(&response);
    let ticket = body["ticket"].as_str().expect("ticket").to_string();
    let (base, workspace_id, handle) = start_server(server).await;

    let url = format!("{base}/ws/workspace/{workspace_id}?ticket={ticket}");
    let (mut socket, _) = connect_async(&url).await.expect("ticket connect");
    match next_message(&mut socket).await {
        ServerMessage::Ready { .. } => {}
        other => panic!("expected ready, got {other:?}"),
    }

    let reused = connect_async(&url).await;
    match reused {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status().as_u16(), 401);
        }
        other => panic!("expected single-use rejection, got {other:?}"),
    }

    let legacy = connect_async(format!(
        "{base}/ws/workspace/{workspace_id}?token=owner-token"
    ))
    .await;
    match legacy {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status().as_u16(), 401);
        }
        other => panic!("expected query-token rejection, got {other:?}"),
    }

    handle.abort();
}

#[test]
fn awareness_updates_use_deltas_and_coalesce_rapid_moves() {
    let hub = RealtimeHub::new(16);
    let mut receiver = hub.subscribe();
    let cursor = |index| Awareness {
        session_id: "s1".to_string(),
        member_id: "m-owner".to_string(),
        name: "Workspace Owner".to_string(),
        color: "#4C8BF5".to_string(),
        page_id: "p-home".to_string(),
        block_id: "p-home-b0".to_string(),
        index,
        selection_end: None,
    };
    hub.update_awareness(cursor(1));
    match receiver.try_recv().unwrap() {
        ServerMessage::Awareness { members } => assert_eq!(members.len(), 1),
        other => panic!("first update is a snapshot: {other:?}"),
    }
    hub.update_awareness(cursor(2));
    match receiver.try_recv().unwrap() {
        ServerMessage::AwarenessDelta { updated, removed } => {
            assert_eq!(updated.len(), 1);
            assert_eq!(updated[0].index, 2);
            assert!(removed.is_empty());
        }
        other => panic!("subsequent update is a delta: {other:?}"),
    }
    hub.update_awareness_batch(vec![cursor(3), cursor(4), cursor(5)]);
    match receiver.try_recv().unwrap() {
        ServerMessage::AwarenessDelta { updated, removed } => {
            assert_eq!(updated.len(), 1, "rapid moves coalesce to one entry");
            assert_eq!(updated[0].index, 5);
            assert!(removed.is_empty());
        }
        other => panic!("coalesced delta expected: {other:?}"),
    }
    hub.leave("s1");
    match receiver.try_recv().unwrap() {
        ServerMessage::Presence { .. } => {}
        other => panic!("presence on leave: {other:?}"),
    }
    match receiver.try_recv().unwrap() {
        ServerMessage::AwarenessDelta { updated, removed } => {
            assert!(updated.is_empty());
            assert_eq!(removed, vec!["s1".to_string()]);
        }
        other => panic!("removal delta expected: {other:?}"),
    }
}
