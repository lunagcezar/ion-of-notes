//! Shared transactional snapshot/outcome conformance contract (spec 0769).

use ion_of_notes::cluster::{ClusterMutationIdentity, ClusterMutationOutcome};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::Workspace;
use ion_of_notes::store::{CollabStore, SnapshotStore, WorkspaceStore};

/// Exercise one adapter's atomic snapshot + durable mutation outcome path.
pub fn assert_snapshot_outcome_contract<S>(store: &S)
where
    S: SnapshotStore + WorkspaceStore + CollabStore,
{
    let mut workspace = Workspace::seed("snapshot-outcome-conformance");
    workspace.settings.id = "snapshot-outcome-conformance".into();
    let mut collab = CollabState::new();
    collab.version = 1;
    collab.next_seq = 1;
    store
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let seeded_collab = CollabStore::load(store)
        .expect("load seeded collab")
        .expect("collab");
    assert_eq!(
        (seeded_collab.version, seeded_collab.next_seq),
        (1, 1),
        "seed snapshot must round-trip collaboration state"
    );
    let identity = ClusterMutationIdentity {
        id: "snapshot-outcome-operation".into(),
        member_id: "__workspace_snapshot__".into(),
        fingerprint: "conformance-fingerprint".into(),
    };
    workspace.name = "Applied during conformance".into();
    workspace.bump_version();
    collab.version = 2;
    let outcome = ClusterMutationOutcome {
        identity: identity.clone(),
        workspace_revision: workspace.version,
        collaboration_revision: collab.version,
        created_at: 42,
        response: None,
        resource: None,
    };
    store
        .persist_with_outcome(&workspace, &collab, None, None, Some(&outcome))
        .expect("atomic snapshot and outcome");
    assert_eq!(
        WorkspaceStore::load(store)
            .expect("load workspace")
            .expect("workspace"),
        workspace
    );
    assert_eq!(
        CollabStore::load(store)
            .expect("load collab")
            .expect("collab")
            .version,
        collab.version
    );
    assert_eq!(
        store
            .load_mutation_outcome(&workspace.settings.id, &identity.member_id, &identity.id)
            .expect("load outcome"),
        Some(outcome.clone())
    );

    // A later snapshot without an outcome must not duplicate or invalidate the
    // existing durable operation.
    let mut later = workspace.clone();
    later.name = "Later snapshot".into();
    later.bump_version();
    collab.version = 3;
    store
        .persist_with_outcome(&later, &collab, None, None, None)
        .expect("later snapshot");
    assert_eq!(
        WorkspaceStore::load(store)
            .expect("load")
            .expect("workspace"),
        later
    );
    assert_eq!(
        CollabStore::load(store)
            .expect("load")
            .expect("collab")
            .version,
        collab.version
    );
    assert_eq!(
        store
            .load_mutation_outcome(&workspace.settings.id, &identity.member_id, &identity.id)
            .expect("load outcome"),
        Some(outcome.clone())
    );

    // Scoped page persistence carries a new outcome atomically while leaving
    // the earlier outcome and other pages intact.
    let mut scoped = later.clone();
    scoped.page_mut("p-start").expect("second seed page").title = "Scoped page title".into();
    scoped.bump_version();
    collab.version = 4;
    let scoped_identity = ClusterMutationIdentity {
        id: "scoped-page-operation".into(),
        member_id: "__workspace_snapshot__".into(),
        fingerprint: "scoped-page-fingerprint".into(),
    };
    let scoped_outcome = ClusterMutationOutcome {
        identity: scoped_identity.clone(),
        workspace_revision: scoped.version,
        collaboration_revision: collab.version,
        created_at: 43,
        response: None,
        resource: None,
    };
    store
        .persist_with_outcome(
            &scoped,
            &collab,
            Some("p-start"),
            None,
            Some(&scoped_outcome),
        )
        .expect("scoped page snapshot with outcome");
    let loaded = WorkspaceStore::load(store)
        .expect("load scoped")
        .expect("workspace");
    assert_eq!(
        loaded.page("p-start").expect("p-start").title,
        "Scoped page title"
    );
    assert_eq!(
        loaded.page("p-home").expect("p-home"),
        later.page("p-home").expect("p-home")
    );
    assert_eq!(
        store
            .load_mutation_outcome(
                &workspace.settings.id,
                &scoped_identity.member_id,
                &scoped_identity.id
            )
            .expect("load scoped outcome"),
        Some(scoped_outcome)
    );
    assert_eq!(
        store
            .load_mutation_outcome(&workspace.settings.id, &identity.member_id, &identity.id)
            .expect("old outcome remains"),
        Some(outcome.clone())
    );

    // Scoped block persistence updates one block without invalidating either
    // durable mutation outcome.
    let block_id = scoped
        .page("p-start")
        .expect("p-start")
        .blocks
        .first()
        .expect("seed block")
        .id
        .clone();
    let mut block_scoped = scoped.clone();
    let block = block_scoped
        .page_mut("p-start")
        .expect("p-start")
        .blocks
        .iter_mut()
        .find(|block| block.id == block_id)
        .expect("block");
    block.text = "Scoped block text".into();
    block_scoped.bump_version();
    collab.version = 5;
    store
        .persist_with_outcome(
            &block_scoped,
            &collab,
            Some("p-start"),
            Some(&block_id),
            None,
        )
        .expect("scoped block snapshot");
    let loaded = WorkspaceStore::load(store)
        .expect("load block scoped")
        .expect("workspace");
    assert_eq!(
        loaded
            .page("p-start")
            .expect("p-start")
            .blocks
            .iter()
            .find(|block| block.id == block_id)
            .expect("block")
            .text,
        "Scoped block text"
    );
    assert_eq!(
        CollabStore::load(store)
            .expect("load collab")
            .expect("collab")
            .version,
        collab.version
    );
    assert_eq!(
        store
            .load_mutation_outcome(&workspace.settings.id, &identity.member_id, &identity.id)
            .expect("old outcome remains"),
        Some(outcome)
    );
}

/// Exercise structural multi-page mutations through the server against a
/// durable adapter and verify reopened workspace order, subtree state, parent
/// markers and digest coherence (spec 0806).
pub fn assert_structural_mutation_contract(
    initial: &Workspace,
    mut open: impl FnMut() -> ion_of_notes::server::WorkspaceServer,
) {
    use ion_of_notes::model::BlockKind;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};

    let v2 = |method: Method, path: &str, body: Option<String>| {
        ApiRequest::new(method, path, body)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token")
    };
    let markers = |workspace: &Workspace, parent: &str, child: &str| {
        workspace
            .page(parent)
            .unwrap()
            .blocks
            .iter()
            .filter(|block| block.kind == BlockKind::ChildPage && block.text == child)
            .count()
    };
    let initial_ids: Vec<String> = initial.pages.iter().map(|page| page.id.clone()).collect();
    let reversed: Vec<String> = initial_ids.iter().rev().cloned().collect();

    let mut server = open();
    let response = server.handle(&v2(
        Method::Post,
        "/api/v2/pages/reorder",
        Some(serde_json::json!({ "ids": reversed }).to_string()),
    ));
    assert_eq!(response.status, 200, "reorder: {}", response.body);
    drop(server);
    let reopened = open();
    let persisted = &reopened.workspace;
    assert_eq!(
        persisted
            .pages
            .iter()
            .map(|page| page.id.clone())
            .collect::<Vec<_>>(),
        reversed,
        "reorder must survive durable reopen on this adapter"
    );
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );

    let mut server = open();
    let response = server.handle(&v2(Method::Post, "/api/v2/pages/child/trash", None));
    assert_eq!(response.status, 200, "trash: {}", response.body);
    drop(server);
    let reopened = open();
    let persisted = &reopened.workspace;
    assert!(persisted.page("child").unwrap().trashed);
    assert!(persisted.page("grand").unwrap().trashed);
    assert_eq!(markers(persisted, "p-home", "child"), 0);
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );

    let mut server = open();
    let response = server.handle(&v2(Method::Post, "/api/v2/pages/child/restore", None));
    assert_eq!(response.status, 200, "restore: {}", response.body);
    drop(server);
    let reopened = open();
    let persisted = &reopened.workspace;
    assert!(!persisted.page("child").unwrap().trashed);
    assert!(!persisted.page("grand").unwrap().trashed);
    assert_eq!(markers(persisted, "p-home", "child"), 1);
    assert_eq!(markers(persisted, "child", "grand"), 1);
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );
}
