//! Opt-in WebSocket cases for the performance integration target.

use super::{LIVE_BYTES, common, measure_requests, workspace_with_blocks};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use futures_util::{SinkExt, StreamExt, future::join_all};
use ion_of_notes::collab::CollabState;
use ion_of_notes::server::{
    OWNER_TOKEN, WorkspaceServer,
    realtime::{ClientMessage, ServerMessage},
    web::router,
};
use ion_of_notes::store::SqliteStore;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use yrs::{Doc, ReadTxn, Text, Transact, Update, updates::decoder::Decode};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
const DEADLINE: Duration = Duration::from_secs(15);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn perf_websocket_collaboration() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        return;
    }
    let rounds = std::env::var("ION_OF_NOTES_WS_PERF_ROUNDS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(12)
        .clamp(4, 100);
    for subscribers in [1, 5, 10, 25] {
        for same_page in [true, false] {
            measure_scenario(subscribers, same_page, rounds).await;
        }
    }
}

async fn measure_scenario(subscribers: usize, same_page: bool, rounds: usize) {
    let path = common::temp_path("perf-websocket", "sqlite3");
    common::remove(&path);
    let store = SqliteStore::open(&path).unwrap();
    let workspace = workspace_with_blocks(2, 20);
    let workspace_id = workspace.settings.id.clone();
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.persist().unwrap();
    let (base, server_task) = common::start_loopback(router(server)).await;
    let address = base.strip_prefix("http://").unwrap();
    let url = format!("ws://{address}/ws/workspace/{workspace_id}");
    let pages = ["page-0", if same_page { "page-0" } else { "page-1" }];
    let label = if same_page {
        "same page"
    } else {
        "different pages"
    };
    let before_connections = LIVE_BYTES.load(Ordering::Relaxed);
    let mut listeners = Vec::with_capacity(subscribers);
    for _ in 0..subscribers {
        listeners.push(connect(&url).await.0);
    }
    let (mut first_socket, _) = connect(&url).await;
    let (mut second_socket, _) = connect(&url).await;
    let (first, second) = tokio::join!(
        sync_editor(&mut first_socket, pages[0], 1),
        sync_editor(&mut second_socket, pages[1], 2),
    );
    let before_edits = LIVE_BYTES.load(Ordering::Relaxed);
    let mut samples = Vec::with_capacity(rounds);
    for round in 0..rounds {
        let a = edit(&first, pages[0], 0, round);
        let b = edit(&second, pages[1], 1, round);
        if round == 1 {
            drop(listeners.pop().unwrap());
        }
        let started = Instant::now();
        tokio::join!(send(&mut first_socket, a), send(&mut second_socket, b));
        let arrivals = join_all(listeners.iter_mut().map(|socket| async move {
            observe_batch(socket, pages).await;
            started.elapsed()
        }))
        .await;
        if let Some(last) = arrivals.into_iter().max() {
            samples.push(last);
        }
        if round == 1 {
            // With one subscriber, wait for the server to commit both edits
            // on an editor socket before trying to replay the missed batch.
            observe_batch(&mut first_socket, pages).await;
            observe_batch(&mut first_socket, pages).await;
            let reconnect_started = Instant::now();
            let (mut socket, latest) = connect(&format!("{url}?since=2")).await;
            assert_eq!(latest, 4);
            for seq in 3..=4 {
                let change = receive(&mut socket, |message| {
                    matches!(message, ServerMessage::Change { .. })
                })
                .await;
                assert!(matches!(change, ServerMessage::Change { change } if change.seq == seq));
            }
            println!(
                "{subscribers} subscribers, {label}, resume {:?}",
                reconnect_started.elapsed()
            );
            listeners.push(socket);
        }
    }
    measure_requests(
        &format!("{subscribers} subscribers, {label}, delivery"),
        &mut samples,
    );
    println!(
        "live Rust allocation bytes before connections, before edits, after edits: {before_connections}, {before_edits}, {}",
        LIVE_BYTES.load(Ordering::Relaxed)
    );

    drop((listeners, first_socket, second_socket));
    server_task.abort();
    let _ = server_task.await;
    let store = SqliteStore::open(&path).unwrap();
    let workspace = store.load_workspace().unwrap().unwrap();
    for (editor, page) in pages.into_iter().enumerate() {
        let text = &workspace.page(page).unwrap().blocks[0].text;
        for round in 0..rounds {
            assert!(text.contains(&format!("[{editor}:{round}]")));
        }
    }
    drop(store);
    common::remove(&path);
}

async fn connect(url: &str) -> (Socket, u64) {
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {OWNER_TOKEN}").parse().unwrap(),
    );
    let (mut socket, _) = tokio::time::timeout(DEADLINE, connect_async(request))
        .await
        .expect("WebSocket connect deadline")
        .unwrap();
    match receive(&mut socket, |message| {
        matches!(message, ServerMessage::Ready { .. })
    })
    .await
    {
        ServerMessage::Ready {
            seq,
            reset_required: false,
            ..
        } => (socket, seq),
        other => panic!("expected resumable connection, got {other:?}"),
    }
}

async fn sync_editor(socket: &mut Socket, page: &str, id: u64) -> Doc {
    send(
        socket,
        ClientMessage::CrdtSync {
            page_id: page.into(),
            state_vector: None,
            generation: None,
        },
    )
    .await;
    let ServerMessage::CrdtSync { update, .. } = receive(socket, |message| {
        matches!(message, ServerMessage::CrdtSync { .. })
    })
    .await
    else {
        unreachable!("message was filtered to CRDT sync");
    };
    let doc = Doc::with_client_id(id);
    doc.transact_mut()
        .apply_update(Update::decode_v1(&BASE64.decode(update).unwrap()).unwrap())
        .unwrap();
    doc
}

fn edit(doc: &Doc, page: &str, editor: usize, round: usize) -> ClientMessage {
    let text = doc.get_or_insert_text(format!("block:{page}-b0"));
    let mut txn = doc.transact_mut();
    let before = txn.state_vector();
    text.insert(&mut txn, 0, &format!("[{editor}:{round}] "));
    ClientMessage::CrdtUpdate {
        page_id: page.into(),
        update: BASE64.encode(txn.encode_diff_v1(&before)),
        generation: None,
    }
}

async fn observe_batch(socket: &mut Socket, mut pages: [&str; 2]) {
    let mut observed = Vec::with_capacity(2);
    for _ in 0..2 {
        if let ServerMessage::CrdtUpdate { page_id, .. } = receive(socket, |message| {
            matches!(message, ServerMessage::CrdtUpdate { .. })
        })
        .await
        {
            observed.push(page_id);
        }
    }
    pages.sort_unstable();
    observed.sort_unstable();
    assert_eq!(observed, pages);
}

async fn send(socket: &mut Socket, message: ClientMessage) {
    tokio::time::timeout(
        DEADLINE,
        socket.send(Message::Text(
            serde_json::to_string(&message).unwrap().into(),
        )),
    )
    .await
    .expect("WebSocket send deadline")
    .unwrap();
}

async fn receive(socket: &mut Socket, accept: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
    tokio::time::timeout(DEADLINE, async {
        loop {
            match socket.next().await.expect("WebSocket ended").unwrap() {
                Message::Text(text) => {
                    let message: ServerMessage = serde_json::from_str(&text).unwrap();
                    assert!(
                        !matches!(
                            message,
                            ServerMessage::Error { .. } | ServerMessage::Resync { .. }
                        ),
                        "{message:?}"
                    );
                    if accept(&message) {
                        return message;
                    }
                }
                Message::Close(frame) => panic!("WebSocket closed: {frame:?}"),
                _ => (),
            }
        }
    })
    .await
    .expect("WebSocket message deadline")
}
