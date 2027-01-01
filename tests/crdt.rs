//! Yrs CRDT merge and WebSocket sync tests (spec-042).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures_util::{SinkExt, StreamExt};
use ion_of_notes::model::{
    Block, BlockKind, Page, PageProperty, PropertyType, PropertyValue, RichText, Workspace,
};
use ion_of_notes::server::crdt::{BlockStructure, RowRegister};
use ion_of_notes::server::realtime::{ClientMessage, ServerMessage};
use ion_of_notes::server::web::router_with_server;
use ion_of_notes::server::{CrdtStore, Method, RequestTransport, WorkspaceServer};
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, Map, ReadTxn, StateVector, Text, Transact, Update};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn page_and_block(server: &WorkspaceServer) -> (String, String) {
    let page = &server.workspace.pages[0];
    (page.id.clone(), page.blocks[0].id.clone())
}

fn apply(doc: &Doc, update: &[u8]) {
    let mut txn = doc.transact_mut();
    txn.apply_update(Update::decode_v1(update).expect("update"))
        .expect("apply");
}

fn edit(doc: &Doc, block_id: &str, index: usize, text: &str) -> Vec<u8> {
    let block = doc.get_or_insert_text(format!("block:{block_id}"));
    let mut txn = doc.transact_mut();
    block.insert(&mut txn, index as u32, text);
    txn.encode_diff_v1(&StateVector::default())
}

#[test]
fn published_yjs_update_keeps_its_wire_bytes_and_unicode_positions() {
    let update = [
        1, 1, 7, 0, 4, 1, 1, b't', 7, b'a', 0xf0, 0x9f, 0x98, 0x80, 0xc3, 0xa7, 0,
    ];
    let doc = Doc::new();
    apply(&doc, &update);
    let text = doc.get_or_insert_text("t");
    assert_eq!(text.get_string(&doc.transact()), "a😀ç");
    assert_eq!(
        doc.transact().encode_diff_v1(&StateVector::default()),
        update
    );

    text.insert(&mut doc.transact_mut(), 5, "é");
    let replica = Doc::new();
    apply(
        &replica,
        &doc.transact().encode_diff_v1(&StateVector::default()),
    );
    assert_eq!(
        replica
            .get_or_insert_text("t")
            .get_string(&replica.transact()),
        "a😀éç"
    );
}

#[test]
fn two_clients_converge_and_the_server_projects_the_text() {
    let mut server = WorkspaceServer::new(Workspace::seed("crdt-tests"));
    let (page_id, block_id) = page_and_block(&server);

    let (initial, _) = server.crdt_sync(&page_id, None).expect("sync");
    let client_a = Doc::new();
    let client_b = Doc::new();
    apply(&client_a, &initial);
    apply(&client_b, &initial);

    let length = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact())
        .len();
    let update_a = edit(&client_a, &block_id, length, " A");
    let update_b = edit(&client_b, &block_id, 0, "B ");

    server
        .apply_crdt_update(&page_id, &update_a, "m-owner")
        .expect("apply A");
    server
        .apply_crdt_update(&page_id, &update_b, "m-owner")
        .expect("apply B");

    apply(&client_a, &update_b);
    apply(&client_b, &update_a);

    let text_a = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact());
    let text_b = client_b
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_b.transact());
    assert_eq!(text_a, text_b);

    let page = server.workspace.page(&page_id).expect("page");
    let block = page
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("block");
    assert_eq!(block.text, text_a);
}

async fn start_shared(
    server: Arc<Mutex<WorkspaceServer>>,
) -> (String, String, String, JoinHandle<()>) {
    let (workspace_id, page_id, block_id) = {
        let server = server.lock().unwrap();
        let page = &server.workspace.pages[0];
        (
            server.workspace.settings.id.clone(),
            page.id.clone(),
            page.blocks[0].id.clone(),
        )
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router_with_server(server);
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (
        format!("ws://{addr}"),
        workspace_id,
        format!("{page_id}:{block_id}"),
        handle,
    )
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

async fn next_crdt_sync(socket: &mut Socket) -> (String, Vec<u8>) {
    loop {
        if let ServerMessage::CrdtSync {
            page_id, update, ..
        } = next_message(socket).await
        {
            return (page_id, BASE64.decode(update).expect("base64 update"));
        }
    }
}

async fn next_crdt_update(socket: &mut Socket) -> (String, Vec<u8>) {
    loop {
        if let ServerMessage::CrdtUpdate {
            page_id, update, ..
        } = next_message(socket).await
        {
            return (page_id, BASE64.decode(update).expect("base64 update"));
        }
    }
}

#[tokio::test]
async fn websocket_crdt_sync_and_update_converge() {
    let shared = Arc::new(Mutex::new(WorkspaceServer::new(Workspace::seed(
        "crdt-tests",
    ))));
    let (base, workspace_id, page_block, handle) = start_shared(shared.clone()).await;
    let (page_id, block_id) = page_block.split_once(':').expect("page:block");

    let mut request = format!("{base}/ws/workspace/{workspace_id}")
        .into_client_request()
        .expect("request");
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_static("Bearer owner-token"),
    );
    let (mut socket, _) = connect_async(request).await.expect("connect");

    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: page_id.to_string(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .expect("sync request");
    let (_, initial) = next_crdt_sync(&mut socket).await;

    let client_a = Doc::new();
    let client_b = Doc::new();
    apply(&client_a, &initial);
    apply(&client_b, &initial);
    let length = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact())
        .len();
    let update = edit(&client_a, block_id, length, " live");

    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: page_id.to_string(),
                update: BASE64.encode(&update),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .expect("crdt update");
    let (_, broadcast) = next_crdt_update(&mut socket).await;
    apply(&client_b, &broadcast);

    let text_a = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact());
    let text_b = client_b
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_b.transact());
    assert_eq!(text_a, text_b);
    assert!(text_a.ends_with(" live"));

    let page = shared
        .lock()
        .unwrap()
        .workspace
        .page(page_id)
        .expect("page")
        .clone();
    let block = page
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("block");
    assert_eq!(block.text, text_a);

    handle.abort();
}

#[test]
fn crdt_sync_is_available_through_the_server_api() {
    let mut server = WorkspaceServer::new(Workspace::seed("crdt-tests"));
    let (page_id, _) = page_and_block(&server);
    let response = server.handle(&common::v2_request(
        Method::Get,
        &format!("/api/v2/pages/{page_id}"),
        None,
    ));
    assert_eq!(response.status, 200);
    assert!(server.crdt_sync(&page_id, None).is_ok());
}

#[test]
fn rest_edit_reseeds_crdt_without_reusing_the_previous_client_id() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-reset"));
    let (page_id, block_id) = page_and_block(&server);
    let (initial, initial_vector) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);

    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.title = "Title after REST edit".into();
    page.blocks[0].text = "Body after REST edit".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    let (update, _) = server
        .crdt_sync(&page_id, Some(&initial_vector))
        .expect("sync after REST edit");
    assert!(!update.is_empty());
    apply(&client, &update);
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "Title after REST edit"
    );
    assert_eq!(
        client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client.transact()),
        "Body after REST edit"
    );
}

#[test]
fn rest_snapshot_reseed_preserves_offline_append_order() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-snapshot-order"));
    let page_id = server.workspace.pages[0].id.clone();
    let block_id = "h2".to_string();
    let (initial, _) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    let text = client.get_or_insert_text(format!("block:{block_id}"));
    let end = text.get_string(&client.transact()).len();
    let offline_append = edit(&client, &block_id, end, " Tablet");

    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.blocks
        .iter_mut()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text = "Server Overview".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    server
        .apply_crdt_update(&page_id, &offline_append, "m-owner")
        .expect("retry offline append after REST snapshot reseed");
    let projected = server
        .workspace
        .page(&page_id)
        .unwrap()
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text
        .clone();
    assert_eq!(
        projected, "Server Overview Tablet",
        "REST snapshot reseed must preserve the offline append position"
    );

    let (update, _) = server
        .crdt_sync(&page_id, None)
        .expect("sync after merged retry");
    apply(&client, &update);
    assert_eq!(
        client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client.transact()),
        "Server Overview Tablet"
    );
}

#[test]
fn rest_snapshot_reseed_preserves_offline_middle_edit_across_both_ends() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-snapshot-middle"));
    let page_id = server.workspace.pages[0].id.clone();
    let block_id = "h2".to_string();
    let (initial, _) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    let offline_edit = edit(&client, &block_id, 4, " local ");

    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.blocks
        .iter_mut()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text = "Server Overview end".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    server
        .apply_crdt_update(&page_id, &offline_edit, "m-owner")
        .expect("retry offline middle edit after REST snapshot reseed");
    let projected = server
        .workspace
        .page(&page_id)
        .unwrap()
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text
        .clone();
    assert_eq!(
        projected, "Server Over local view end",
        "REST snapshot reseed must preserve the offline middle edit between both new ends"
    );

    let (update, _) = server
        .crdt_sync(&page_id, None)
        .expect("sync after merged retry");
    apply(&client, &update);
    assert_eq!(
        client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client.transact()),
        "Server Over local view end"
    );
}

#[test]
fn rest_snapshot_reseed_preserves_offline_middle_edit_past_myers_budget() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-snapshot-distance"));
    let page_id = server.workspace.pages[0].id.clone();
    let block_id = "h2".to_string();
    let (initial, _) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    let offline_edit = edit(&client, &block_id, 4, " local ");

    let prefix = "P".repeat(128);
    let suffix = "S".repeat(129);
    let desired = format!("{prefix}Overview{suffix}");
    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.blocks
        .iter_mut()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text = desired.clone();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    server
        .apply_crdt_update(&page_id, &offline_edit, "m-owner")
        .expect("retry offline middle edit after large REST reseed");
    let expected = format!("{prefix}Over local view{suffix}");
    let projected = server
        .workspace
        .page(&page_id)
        .unwrap()
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("heading block")
        .text
        .clone();
    assert_eq!(projected, expected);
}

#[test]
fn two_nodes_seed_different_revisions_without_client_id_collisions() {
    use ion_of_notes::server::OWNER_TOKEN;

    let fixture = ion_of_notes::cluster::ClusterWiring::new(
        "node-a",
        std::sync::Arc::new(ion_of_notes::cluster::InMemoryRevisionCoordinator::new()),
        std::sync::Arc::new(ion_of_notes::cluster::InMemoryContentStore::default()),
        std::sync::Arc::new(ion_of_notes::cluster::InMemoryEventBus::new(64)),
        std::sync::Arc::new(ion_of_notes::cluster::InMemoryWorkerCoordinator::new()),
    );
    assert_eq!(fixture.node_id(), "node-a");
    let mut server = WorkspaceServer::new(Workspace::seed("crdt-revisions"));
    let (page_id, block_id) = page_and_block(&server);
    let first = server.crdt_sync(&page_id, None).expect("first seed").0;
    let first_client = Doc::new();
    apply(&first_client, &first);

    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.title = "Changed revision".into();
    page.blocks[0].text = "Changed body".into();
    let response = server.handle(
        &ion_of_notes::server::ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);
    let second = server.crdt_sync(&page_id, None).expect("second seed").0;
    let second_client = Doc::new();
    apply(&second_client, &second);
    assert_eq!(
        second_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&second_client.transact()),
        "Changed body"
    );
    // A stale client applying the new update converges without duplicated
    // baseline items from a colliding client id.
    apply(&first_client, &second);
    assert_eq!(
        first_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&first_client.transact()),
        "Changed body"
    );
}

#[test]
fn rest_edit_reseeds_non_ascii_title_and_body_without_corruption() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-unicode-reset"));
    let (page_id, block_id) = page_and_block(&server);
    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.title = "Café 😀 antigo".into();
    page.blocks[0].text = "Ação inicial com acentos".into();
    let seed = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(seed.status, 200, "{}", seed.body);
    page = common::data(&seed);

    let (initial, initial_vector) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "Café 😀 antigo"
    );

    let mut changed = page.clone();
    changed.title = "Título renovado 😀".into();
    changed.blocks[0].text = "Texto novo com coração 💙".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    let (update, _) = server
        .crdt_sync(&page_id, Some(&initial_vector))
        .expect("sync after unicode REST edit");
    assert!(!update.is_empty());
    apply(&client, &update);
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "Título renovado 😀"
    );
    assert_eq!(
        client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client.transact()),
        "Texto novo com coração 💙"
    );
    let projected = server.workspace.page(&page_id).unwrap();
    assert_eq!(projected.title, "Título renovado 😀");
    assert_eq!(projected.blocks[0].text, "Texto novo com coração 💙");
}

#[test]
fn unsynced_and_generation_documents_reseed_without_copying_history() {
    use ion_of_notes::server::CrdtStore;
    use yrs::StateVector;
    use yrs::updates::decoder::Decode;

    let mut workspace = Workspace::seed("crdt-in-place");
    let page_id = "p-home";
    let store = CrdtStore::new();
    store.ensure_page(&workspace, page_id).unwrap();
    workspace.page_mut(page_id).unwrap().title = "In-place title".into();
    workspace.page_mut(page_id).unwrap().blocks[0].text = "In-place body".into();
    // No client ever synchronized this lazy seed, so the replacement reuses
    // the document in place without copying history.
    store.reseed_page(&workspace, page_id).unwrap();
    let (initial, vector_before) = store.sync(&workspace, page_id, None).unwrap();
    let client = Doc::new();
    apply(&client, &initial);
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "In-place title"
    );
    let client_ids_before: Vec<u64> = StateVector::decode_v1(&vector_before)
        .unwrap()
        .iter()
        .map(|(client, _)| client.get())
        .collect();

    // Once a client has observed the generation document, later replacements
    // continue under the same generation client id with increasing clocks.
    workspace.page_mut(page_id).unwrap().title = "Second title".into();
    workspace.page_mut(page_id).unwrap().blocks[0].text = "Second body".into();
    store.reseed_page(&workspace, page_id).unwrap();
    let (update, vector_after) = store
        .sync(&workspace, page_id, Some(&vector_before))
        .unwrap();
    apply(&client, &update);
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "Second title"
    );
    let client_ids_after: Vec<u64> = StateVector::decode_v1(&vector_after)
        .unwrap()
        .iter()
        .map(|(client, _)| client.get())
        .collect();
    assert_eq!(client_ids_before, client_ids_after);
}

#[test]
fn lazy_seed_client_id_differs_from_generation_seed_at_same_revision() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};
    use std::collections::BTreeSet;
    use yrs::StateVector;
    use yrs::updates::decoder::Decode;

    fn client_ids(vector: &[u8]) -> BTreeSet<u64> {
        StateVector::decode_v1(vector)
            .expect("state vector")
            .iter()
            .map(|(client, _)| client.get())
            .collect()
    }

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-lazy-generation"));
    let (page_id, _) = page_and_block(&server);
    let (_, initial_vector) = server.crdt_sync(&page_id, None).expect("initial sync");
    let initial_clients = client_ids(&initial_vector);
    assert_eq!(initial_clients.len(), 1);

    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.title = "Edited title".into();
    page.blocks[0].text = "Edited body".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);
    let (_, generation_vector) = server.crdt_sync(&page_id, None).expect("generation sync");
    let generation_clients = client_ids(&generation_vector);
    let new_generation: BTreeSet<u64> = generation_clients
        .difference(&initial_clients)
        .copied()
        .collect();
    assert_eq!(new_generation.len(), 1, "one fresh generation client id");

    let mut fresh = WorkspaceServer::new(server.workspace.clone());
    let (_, lazy_vector) = fresh.crdt_sync(&page_id, None).expect("fresh lazy sync");
    let lazy_clients = client_ids(&lazy_vector);
    assert_eq!(lazy_clients.len(), 1);
    assert!(
        lazy_clients.is_disjoint(&new_generation),
        "lazy snapshot seed must not reuse the generation client id"
    );
}

fn remote_doc(store: &CrdtStore, workspace: &Workspace, page_id: &str) -> Doc {
    let (update, _) = store.sync(workspace, page_id, None).expect("initial sync");
    let doc = Doc::new();
    apply(&doc, &update);
    doc
}

#[test]
fn repeated_authoritative_replacements_do_not_reencode_unchanged_page_content() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};
    use yrs::updates::encoder::Encode;

    let mut workspace = Workspace::new("crdt-delta-encoding");
    let mut page = Page::new("p-100", "Original title", "");
    page.blocks = (0..100)
        .map(|index| {
            Block::new(
                format!("block-{index}"),
                BlockKind::Paragraph,
                format!("body {index}"),
            )
        })
        .collect();
    workspace.add_page(page).unwrap();

    let mut server = WorkspaceServer::new(workspace);
    let (initial, _) = server.crdt_sync("p-100", None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    let initial_len = initial.len();
    let mut lengths = vec![initial_len];
    for revision in 0..4 {
        let mut changed = server.workspace.page("p-100").unwrap().clone();
        changed.title = format!("Title {revision}");
        changed.blocks[0].text = format!("updated body {revision}");
        let response = server.handle(
            &ApiRequest::new(
                Method::Patch,
                "/api/pages/p-100",
                Some(serde_json::to_string(&changed).unwrap()),
            )
            .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
        );
        assert_eq!(response.status, 200, "{}", response.body);
        let vector = { client.transact().state_vector().encode_v1() };
        let (update, _) = server
            .crdt_sync("p-100", Some(&vector))
            .expect("returning client sync");
        apply(&client, &update);
        assert_eq!(
            client
                .get_or_insert_text("title")
                .get_string(&client.transact()),
            format!("Title {revision}")
        );
        assert_eq!(
            client
                .get_or_insert_text("block:block-0")
                .get_string(&client.transact()),
            format!("updated body {revision}")
        );
        let (full, _) = server.crdt_sync("p-100", None).expect("full sync");
        lengths.push(full.len());
    }
    assert!(
        lengths.last().copied().unwrap() < initial_len + 8_192,
        "unchanged page content was re-encoded into CRDT history: {lengths:?}"
    );
}

#[test]
fn checkpoint_generation_resets_stale_clients_and_converges() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-checkpoint"));
    let (page_id, block_id) = page_and_block(&server);
    let initial = server
        .crdt_sync_with_generation(&page_id, None, None)
        .expect("initial sync");
    assert_eq!(initial.generation, 0);
    assert!(!initial.reset_required);
    let stale_client = Doc::new();
    apply(&stale_client, &initial.update);
    let stale_edit = edit(&stale_client, &block_id, 0, "Stale ");

    server.set_crdt_checkpoint_history_ops(0);
    let mut page = server.workspace.page(&page_id).unwrap().clone();
    page.title = "Checkpoint title".into();
    page.blocks[0].text = "Checkpoint body".into();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    let stale = server
        .crdt_sync_with_generation(
            &page_id,
            Some(&initial.state_vector),
            Some(initial.generation),
        )
        .expect("stale sync");
    assert!(stale.reset_required);
    assert!(stale.generation > initial.generation);
    let reset_client = Doc::new();
    apply(&reset_client, &stale.update);
    assert_eq!(
        reset_client
            .get_or_insert_text("title")
            .get_string(&reset_client.transact()),
        "Checkpoint title"
    );
    assert_eq!(
        reset_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&reset_client.transact()),
        "Checkpoint body"
    );

    let current = server
        .crdt_sync_with_generation(&page_id, Some(&stale.state_vector), Some(stale.generation))
        .expect("current sync");
    assert!(!current.reset_required);
    assert_eq!(current.generation, stale.generation);
    apply(&reset_client, &current.update);
    assert_eq!(
        reset_client
            .get_or_insert_text("title")
            .get_string(&reset_client.transact()),
        "Checkpoint title"
    );
    assert_eq!(
        reset_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&reset_client.transact()),
        "Checkpoint body"
    );

    let legacy = server
        .crdt_sync_with_generation(&page_id, Some(&initial.state_vector), None)
        .expect("legacy stale sync");
    assert!(legacy.reset_required);

    let rejected = server
        .apply_crdt_update_with_generation(&page_id, &stale_edit, "m-owner", Some(0))
        .expect_err("stale-generation update must be rejected");
    assert!(rejected.contains("generation changed"));
    assert_eq!(
        server.workspace.page(&page_id).unwrap().blocks[0].text,
        "Checkpoint body"
    );

    server.set_crdt_checkpoint_history_ops(usize::MAX);
    let update = edit(&reset_client, &block_id, 0, "Next ");
    server
        .apply_crdt_update(&page_id, &update, "m-owner")
        .expect("apply after checkpoint");
    assert_eq!(
        server.workspace.page(&page_id).unwrap().blocks[0].text,
        "Next Checkpoint body"
    );
    assert_eq!(
        reset_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&reset_client.transact()),
        "Next Checkpoint body"
    );
    let updated = server
        .crdt_sync_with_generation(&page_id, Some(&stale.state_vector), Some(stale.generation))
        .expect("sync after checkpoint edit");
    assert!(!updated.reset_required);
    apply(&reset_client, &updated.update);
    assert_eq!(
        reset_client
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&reset_client.transact()),
        "Next Checkpoint body"
    );
}

#[test]
fn checkpoint_compacts_client_edits_and_publishes_reset() {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-checkpoint-edit"));
    let (page_id, block_id) = page_and_block(&server);
    let initial = server
        .crdt_sync_with_generation(&page_id, None, None)
        .expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial.update);
    let initial_text = client
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client.transact());
    let mut notifications = server.realtime().subscribe();
    server.set_crdt_checkpoint_history_ops(0);
    let update = edit(&client, &block_id, 0, "Live ");
    let returned = server
        .apply_crdt_update(&page_id, &update, "m-owner")
        .expect("apply edit");
    let message = notifications
        .try_recv()
        .expect("checkpoint reset broadcast");
    let ServerMessage::CrdtReset {
        page_id: reset_page,
        update: encoded,
        generation,
    } = message
    else {
        panic!("expected CrdtReset, got {message:?}");
    };
    assert_eq!(reset_page, page_id);
    assert!(generation > initial.generation);
    let bytes = BASE64.decode(encoded).expect("reset update");
    assert_eq!(
        bytes, returned,
        "returned update must be the full checkpoint snapshot"
    );
    let reset = Doc::new();
    apply(&reset, &bytes);
    assert_eq!(
        reset
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&reset.transact()),
        format!("Live {initial_text}")
    );
    let stale = server
        .crdt_sync_with_generation(&page_id, Some(&initial.state_vector), Some(0))
        .expect("stale sync");
    assert!(stale.reset_required);
    assert_eq!(stale.generation, generation);
}

#[test]
fn authoritative_replacement_converges_changed_structure_properties_and_text() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};
    use std::collections::BTreeSet;
    use yrs::updates::encoder::Encode;
    use yrs::{Map, ReadTxn};

    let workspace = Workspace::seed("crdt-structure-delta");
    let mut server = WorkspaceServer::new(workspace);
    let (initial, _) = server.crdt_sync("p-home", None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    let removed = server
        .workspace
        .page("p-home")
        .unwrap()
        .blocks
        .last()
        .unwrap()
        .id
        .clone();

    let mut changed = server.workspace.page("p-home").unwrap().clone();
    changed.title = "Delta title".into();
    changed.blocks.retain(|block| block.id != removed);
    changed.blocks[0].text = "Updated first body".into();
    changed.blocks.push(Block::new(
        "added-by-replace",
        BlockKind::Paragraph,
        "Added body",
    ));
    changed.properties.insert(
        "priority".into(),
        PageProperty::new(
            "priority",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("Urgent")]),
        ),
    );
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            "/api/pages/p-home",
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    let vector = { client.transact().state_vector().encode_v1() };
    let (update, _) = server
        .crdt_sync("p-home", Some(&vector))
        .expect("returning client sync");
    apply(&client, &update);
    let structure_map = client.get_or_insert_map("structure");
    let structure_keys: BTreeSet<String> = {
        let txn = client.transact();
        structure_map
            .iter(&txn)
            .map(|(key, _)| key.to_string())
            .collect()
    };
    assert!(!structure_keys.contains(&removed));
    assert!(structure_keys.contains("added-by-replace"));
    assert_eq!(
        client
            .get_or_insert_text("title")
            .get_string(&client.transact()),
        "Delta title"
    );
    assert_eq!(
        client
            .get_or_insert_text(format!("block:{}", changed.blocks[0].id))
            .get_string(&client.transact()),
        "Updated first body"
    );
    assert_eq!(
        client
            .get_or_insert_text("block:added-by-replace")
            .get_string(&client.transact()),
        "Added body"
    );
    let properties_map = client.get_or_insert_map("properties");
    let property = {
        let txn = client.transact();
        properties_map
            .get(&txn, "priority")
            .map(|value| value.to_string(&txn))
    };
    assert!(property.as_deref().unwrap_or("").contains("Urgent"));
    let projected = server.workspace.page("p-home").unwrap();
    assert_eq!(projected.title, "Delta title");
    assert!(projected.blocks.iter().all(|block| block.id != removed));
    assert!(
        projected
            .blocks
            .iter()
            .any(|block| block.id == "added-by-replace")
    );
}

#[test]
fn structure_registers_project_inserts_moves_and_deletes() {
    let workspace = Workspace::seed("crdt-structure");
    let store = CrdtStore::new();
    let remote = remote_doc(&store, &workspace, "p-home");
    let structure = remote.get_or_insert_map("structure");

    let mut inserted = Block::new("crdt-new", BlockKind::Paragraph, "Inserted");
    inserted.children.clear();
    let h1 = workspace.block("h1").expect("h1").clone();
    let mut moved = h1.clone();
    moved.children.clear();
    let update = {
        let mut txn = remote.transact_mut();
        structure.insert(
            &mut txn,
            "crdt-new",
            serde_json::to_string(&BlockStructure {
                parent_id: None,
                position: 0,
                block: inserted,
            })
            .expect("inserted json"),
        );
        structure.insert(
            &mut txn,
            "h1",
            serde_json::to_string(&BlockStructure {
                parent_id: None,
                position: 99,
                block: moved,
            })
            .expect("moved json"),
        );
        structure.remove(&mut txn, "h2");
        txn.encode_diff_v1(&StateVector::default())
    };

    store
        .apply_update(&workspace, "p-home", &update)
        .expect("apply");
    let mut projected = workspace.clone();
    store.project(&mut projected, "p-home").expect("project");
    let page = projected.page("p-home").expect("page");
    assert_eq!(
        page.blocks.first().map(|block| block.id.as_str()),
        Some("crdt-new")
    );
    assert!(page.blocks.iter().any(|block| block.id == "h1"));
    assert!(!page.blocks.iter().any(|block| block.id == "h2"));
    assert_eq!(
        page.blocks.last().map(|block| block.id.as_str()),
        Some("h1")
    );
}

#[test]
fn property_registers_project_and_remove_page_properties() {
    let workspace = Workspace::seed("crdt-properties");
    let store = CrdtStore::new();
    let remote = remote_doc(&store, &workspace, "p-home");
    let properties = remote.get_or_insert_map("properties");
    let property = PageProperty::new(
        "priority",
        PropertyType::RichText,
        PropertyValue::RichText(vec![RichText::text("High")]),
    );

    let update = {
        let mut txn = remote.transact_mut();
        properties.insert(
            &mut txn,
            "priority",
            serde_json::to_string(&property).expect("property json"),
        );
        txn.encode_diff_v1(&StateVector::default())
    };
    store
        .apply_update(&workspace, "p-home", &update)
        .expect("apply");
    let mut projected = workspace.clone();
    store.project(&mut projected, "p-home").expect("project");
    assert_eq!(
        projected
            .page("p-home")
            .expect("page")
            .properties
            .get("priority"),
        Some(&property)
    );

    let update = {
        let mut txn = remote.transact_mut();
        properties.remove(&mut txn, "priority");
        txn.encode_diff_v1(&StateVector::default())
    };
    store
        .apply_update(&projected, "p-home", &update)
        .expect("apply remove");
    store
        .project(&mut projected, "p-home")
        .expect("project remove");
    assert!(
        !projected
            .page("p-home")
            .expect("page")
            .properties
            .contains_key("priority")
    );
}

#[test]
fn row_registers_project_database_cells_and_explicit_deletion() {
    let mut workspace = Workspace::seed("crdt-rows");
    workspace.ensure_data_sources();
    let data_source_id = "ds-p-tasks";
    let row = workspace
        .data_source(data_source_id)
        .expect("data source")
        .rows[0]
        .clone();
    let store = CrdtStore::new();
    let remote = remote_doc(&store, &workspace, "p-tasks");
    let rows = remote.get_or_insert_map("rows");
    let key = format!("{data_source_id}/{}", row.id);
    let mut edited = row.clone();
    edited.properties.insert(
        "assignee".to_string(),
        PageProperty::new(
            "assignee",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("Alex")]),
        ),
    );

    let update = {
        let mut txn = remote.transact_mut();
        rows.insert(
            &mut txn,
            key.clone(),
            serde_json::to_string(&RowRegister {
                data_source_id: data_source_id.to_string(),
                page: edited.clone(),
                deleted: false,
            })
            .expect("row json"),
        );
        txn.encode_diff_v1(&StateVector::default())
    };
    store
        .apply_update(&workspace, "p-tasks", &update)
        .expect("apply");
    let mut projected = workspace.clone();
    store.project(&mut projected, "p-tasks").expect("project");
    let saved = projected
        .data_source(data_source_id)
        .expect("data source")
        .rows
        .iter()
        .find(|candidate| candidate.id == row.id)
        .expect("row");
    assert_eq!(
        saved.properties.get("assignee"),
        edited.properties.get("assignee")
    );

    let update = {
        let mut txn = remote.transact_mut();
        rows.insert(
            &mut txn,
            key,
            serde_json::to_string(&RowRegister {
                data_source_id: data_source_id.to_string(),
                page: edited,
                deleted: true,
            })
            .expect("deleted json"),
        );
        txn.encode_diff_v1(&StateVector::default())
    };
    store
        .apply_update(&projected, "p-tasks", &update)
        .expect("apply delete");
    store
        .project(&mut projected, "p-tasks")
        .expect("project delete");
    assert!(
        !projected
            .data_source(data_source_id)
            .expect("data source")
            .rows
            .iter()
            .any(|candidate| candidate.id == row.id)
    );
}

#[test]
fn repeated_authoritative_replacements_converge_returning_clients() {
    use ion_of_notes::server::{ApiRequest, OWNER_TOKEN};
    use yrs::updates::encoder::Encode;

    let mut server = WorkspaceServer::new(Workspace::seed("crdt-repeated-replacements"));
    let (page_id, block_id) = page_and_block(&server);
    let (initial, _) = server.crdt_sync(&page_id, None).expect("initial sync");
    let client = Doc::new();
    apply(&client, &initial);
    for revision in 0..6 {
        let title = format!("Repeated title {revision}");
        let body = format!("Repeated body {revision}");
        let mut page = server.workspace.page(&page_id).unwrap().clone();
        page.title = title.clone();
        page.blocks[0].text = body.clone();
        let response = server.handle(
            &ApiRequest::new(
                Method::Patch,
                format!("/api/pages/{page_id}"),
                Some(serde_json::to_string(&page).unwrap()),
            )
            .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
        );
        assert_eq!(response.status, 200, "{}", response.body);
        let vector = {
            let txn = client.transact();
            txn.state_vector().encode_v1()
        };
        let (update, _) = server
            .crdt_sync(&page_id, Some(&vector))
            .expect("sync returning client");
        apply(&client, &update);
        assert_eq!(
            client
                .get_or_insert_text("title")
                .get_string(&client.transact()),
            title,
            "revision {revision} title"
        );
        assert_eq!(
            client
                .get_or_insert_text(format!("block:{block_id}"))
                .get_string(&client.transact()),
            body,
            "revision {revision} body"
        );
        assert_eq!(
            server.workspace.page(&page_id).unwrap().blocks[0].text,
            body
        );
    }
}
