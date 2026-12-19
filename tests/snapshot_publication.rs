mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;

#[test]
fn snapshot_publication_is_immutable_and_shares_copy_on_write_state() {
    let mut server = WorkspaceServer::new(Workspace::seed("snapshot-publication"));
    server.enable_read_snapshots();
    let first = server
        .snapshot_cell()
        .read()
        .unwrap()
        .clone()
        .expect("initial snapshot");
    let old_title = first.workspace.pages[0].title.clone();
    let old_text = first.workspace.pages[0].blocks[0].text.clone();
    let old_version = first.version;

    // Mutating one page through copy-on-write must not change published snapshots.
    {
        let page = server.workspace.page_mut("p-home").expect("seed page");
        page.title = "Edited title".into();
        page.blocks[0].text = "Edited body".into();
    }
    server.workspace.version = server.workspace.version.wrapping_add(1);
    server.publish_snapshot();
    let second = server
        .snapshot_cell()
        .read()
        .unwrap()
        .clone()
        .expect("published snapshot");
    assert!(second.version > old_version);
    assert_eq!(second.workspace.pages[0].title, "Edited title");
    assert_eq!(second.workspace.pages[0].blocks[0].text, "Edited body");
    assert_eq!(first.workspace.pages[0].title, old_title);
    assert_eq!(first.workspace.pages[0].blocks[0].text, old_text);
    // Repeated reads share the published Arc pointers rather than copying pages.
    let same = first.clone();
    assert!(std::sync::Arc::ptr_eq(&first.workspace, &same.workspace));
    assert!(std::sync::Arc::ptr_eq(&first.collab, &same.collab));
    assert_eq!(first.workspace.pages.len(), second.workspace.pages.len());
    // A workspace-only change reuses the published collaboration Arc.
    let mut server = WorkspaceServer::new(Workspace::seed("snapshot-collab-reuse"));
    server.enable_read_snapshots();
    let first = server.snapshot_cell().read().unwrap().clone().unwrap();
    server.workspace.version = server.workspace.version.wrapping_add(1);
    server.publish_snapshot();
    let second = server.snapshot_cell().read().unwrap().clone().unwrap();
    assert!(std::sync::Arc::ptr_eq(&first.collab, &second.collab));
    server.collab.version = server.collab.version.wrapping_add(1);
    server.publish_snapshot();
    let third = server.snapshot_cell().read().unwrap().clone().unwrap();
    assert!(!std::sync::Arc::ptr_eq(&second.collab, &third.collab));
}
