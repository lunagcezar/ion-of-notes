//! Deterministic command-sequence invariants across memory and SQLite adapters
//! (spec 0835).

mod common;

use ion_of_notes::app::DesktopApi;
use ion_of_notes::client::Client;
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{PageDraft, Workspace, WorkspaceIntegrity};
use ion_of_notes::ops::{backup_workspace, restore_workspace};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::store::{SnapshotStore, SqliteStore};
use std::collections::HashMap;
use std::path::Path;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn index(&mut self, len: usize) -> usize {
        if len == 0 {
            0
        } else {
            (self.next() as usize) % len
        }
    }
}

fn run_sequence(
    mut client: Client<DesktopApi>,
    seed: u64,
    steps: usize,
    sqlite_database: Option<&Path>,
) -> Workspace {
    let mut previous = client.workspace_v2().expect("initial workspace");
    let mut cursor = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation")
        .collaboration_cursor;
    let mut revisions: HashMap<String, u64> = previous
        .pages
        .iter()
        .map(|page| (page.id.clone(), page.edit_revision))
        .collect();
    assert!(WorkspaceIntegrity::validate(&previous).is_ok());
    assert_eq!(previous.compute_revision_digest(), previous.revision_digest);

    let mut rng = Rng(seed);
    for step in 0..steps {
        let current = client.workspace_v2().expect("workspace before step");
        let active: Vec<String> = current
            .pages
            .iter()
            .filter(|page| !page.trashed)
            .map(|page| page.id.clone())
            .collect();
        let trashed: Vec<String> = current
            .pages
            .iter()
            .filter(|page| page.trashed)
            .map(|page| page.id.clone())
            .collect();
        match rng.index(8) {
            0 => {
                let parent = if rng.next().is_multiple_of(2) && !active.is_empty() {
                    Some(active[rng.index(active.len())].clone())
                } else {
                    None
                };
                let _ = client.create_page_v2(&PageDraft {
                    title: format!("Generated page {step}"),
                    icon: String::new(),
                    parent,
                });
            }
            1 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                if let Ok(mut page) = client.get_page_v2(&id) {
                    page.title = format!("Edited {step}");
                    page.favorite = !page.favorite;
                    let _ = client.update_page_v2(&page);
                }
            }
            2 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                let _ = client.trash_page_v2(&id);
            }
            3 if !trashed.is_empty() => {
                let id = trashed[rng.index(trashed.len())].clone();
                let _ = client.restore_page_v2(&id);
            }
            4 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                let moved = {
                    let subtree = current.subtree_ids(&id);
                    let candidates: Vec<String> = active
                        .iter()
                        .filter(|candidate| !subtree.contains(candidate))
                        .cloned()
                        .collect();
                    if rng.next().is_multiple_of(3) || candidates.is_empty() {
                        None
                    } else {
                        Some(candidates[rng.index(candidates.len())].clone())
                    }
                };
                let _ = client.move_page_v2(&id, moved.as_deref());
            }
            5 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                let _ = client.duplicate_page_v2(&id);
            }
            6 if !active.is_empty() => {
                let mut ids: Vec<String> =
                    current.pages.iter().map(|page| page.id.clone()).collect();
                let offset = 1 + rng.index(ids.len());
                ids.rotate_left(offset);
                let _ = client.reorder_pages_v2(&ids);
            }
            _ => {
                let mut replacement = current.clone();
                replacement.name = format!("Sequence name {step}");
                let _ = client.replace_workspace_v2(&replacement);
            }
        }

        if let DesktopApi::Local(server) = client.api_mut() {
            server.flush_persistence().expect("flush persistence");
        }
        let workspace = client.workspace_v2().expect("workspace after step");
        WorkspaceIntegrity::validate(&workspace).expect("workspace invariant");
        assert_eq!(
            workspace.compute_revision_digest(),
            workspace.revision_digest,
            "digest coherence after step {step}"
        );
        for page in &workspace.pages {
            if let Some(previous_revision) = revisions.get(&page.id) {
                assert!(
                    page.edit_revision >= *previous_revision,
                    "edit revision regressed for {} at step {step}: {} -> {}",
                    page.id,
                    previous_revision,
                    page.edit_revision
                );
            }
            revisions.insert(page.id.clone(), page.edit_revision);
        }
        let confirmation = client
            .workspace_confirmation_v2(cursor)
            .expect("incremental confirmation");
        if !confirmation.reset_required {
            let reconstructed = confirmation
                .apply_to(&previous)
                .expect("incremental confirmation reconstructs current workspace");
            assert_eq!(
                reconstructed, workspace,
                "incremental confirmation equals full snapshot after step {step}"
            );
        }
        cursor = confirmation.collaboration_cursor;
        previous = workspace;
    }

    if let Some(database) = sqlite_database {
        if let DesktopApi::Local(server) = client.api_mut() {
            server.flush_persistence().expect("final flush");
        }
        let persisted = SqliteStore::open(database)
            .expect("reopen sqlite")
            .load_workspace()
            .expect("load persisted")
            .expect("persisted workspace");
        assert_eq!(persisted, previous, "durability after SQLite reopen");
        let root = database.parent().expect("database parent");
        let uploads = root.join("uploads");
        std::fs::create_dir_all(&uploads).expect("uploads dir");
        let bundle = root.join("bundle");
        let destination = root.join("restored");
        backup_workspace(database, &uploads, &bundle).expect("backup sequence workspace");
        restore_workspace(&bundle, &destination).expect("restore sequence workspace");
        let restored = SqliteStore::open(destination.join("database.sqlite3"))
            .expect("open restored")
            .load_workspace()
            .expect("load restored")
            .expect("restored workspace");
        assert_eq!(restored, previous, "backup/restore recoverability");
        WorkspaceIntegrity::validate(&restored).expect("restored integrity");
    }
    previous
}

#[test]
fn deterministic_command_sequences_preserve_invariants_in_memory_and_sqlite() {
    let mut workspace = Workspace::seed("sequence-memory");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();
    let memory = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let final_memory = run_sequence(memory, 0x5100_1234, 36, None);
    assert!(
        final_memory.pages.len() > Workspace::seed("seed").pages.len(),
        "sequence creates pages and keeps them coherent"
    );

    let root = common::temp_dir("workspace-sequence-sqlite");
    let database = root.join("database.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite store");
    store
        .persist_snapshots(&workspace.clone(), &CollabState::new())
        .expect("seed snapshots");
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    let sqlite = Client::new(DesktopApi::Local(Box::new(server)));
    let final_sqlite = run_sequence(sqlite, 0x5100_1234, 36, Some(&database));
    assert_eq!(
        final_memory
            .pages
            .iter()
            .map(|p| &p.title)
            .collect::<Vec<_>>(),
        final_sqlite
            .pages
            .iter()
            .map(|p| &p.title)
            .collect::<Vec<_>>(),
        "same deterministic sequence yields equivalent page content on both adapters"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn structural_subtree_sequence_restores_coherently_before_restart_backup_and_restore() {
    let workspace = Workspace::seed("structural-sequence");
    let root = common::temp_dir("workspace-structural-sequence");
    let database = root.join("database.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite store");
    store
        .persist_snapshots(&workspace.clone(), &CollabState::new())
        .expect("seed snapshots");
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));

    client.trash_page_v2("p-projects").expect("trash parent");
    client.restore_page_v2("p-tasks").expect("restore child");
    let workspace = client.workspace_v2().expect("workspace");
    assert!(!workspace.page("p-projects").unwrap().trashed);
    assert!(!workspace.page("p-tasks").unwrap().trashed);
    client
        .move_page_v2("p-tasks", Some("p-home"))
        .expect("move subtree");
    client
        .duplicate_page_v2("p-home")
        .expect("duplicate subtree page");
    let full = client.workspace_v2().expect("final structural workspace");
    assert!(WorkspaceIntegrity::validate(&full).is_ok());
    assert_eq!(full.compute_revision_digest(), full.revision_digest);
    if let DesktopApi::Local(server) = client.api_mut() {
        server.flush_persistence().expect("flush");
    }
    let bundle = root.join("bundle");
    let uploads = root.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    backup_workspace(&database, &uploads, &bundle).expect("backup");
    let destination = root.join("restored");
    restore_workspace(&bundle, &destination).expect("restore");
    let restored = SqliteStore::open(destination.join("database.sqlite3"))
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(restored, full);
    let _ = std::fs::remove_dir_all(root);
}
