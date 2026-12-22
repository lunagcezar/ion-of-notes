use ion_of_notes::{collab::CollabState, model::Page, store::CollabStore};

pub fn assert_history_contract<S: CollabStore>(open: impl Fn() -> S) {
    let store = open();
    let mut initial = CollabState::new();
    initial.record_version(&Page::new("contract-a", "Original", ""), "m-owner");
    store.persist(&initial).unwrap();
    drop(store);

    let store = open();
    assert_eq!(store.load().unwrap().unwrap(), initial);
    store.persist(&initial).unwrap();

    let mut conflict = initial.clone();
    conflict.versions[0].actor = "different actor".into();
    conflict.members[0].name = "Uncommitted name".into();
    assert!(store.persist(&conflict).is_err());

    let mut duplicate = initial.clone();
    duplicate.versions.push(initial.versions[0].clone());
    assert!(store.persist(&duplicate).is_err());

    // Same metadata/key but different snapshot content must also conflict.
    let mut other = CollabState::new();
    other.record_version(
        &Page::new("contract-a", "Different snapshot", ""),
        "m-owner",
    );
    let mut snapshot_revision = other.versions[0].clone();
    snapshot_revision.page_id = initial.versions[0].page_id.clone();
    snapshot_revision.version = initial.versions[0].version;
    snapshot_revision.title = initial.versions[0].title.clone();
    snapshot_revision.actor = initial.versions[0].actor.clone();
    snapshot_revision.updated_at = initial.versions[0].updated_at.clone();
    let mut snapshot_conflict = initial.clone();
    snapshot_conflict.versions[0].snapshot = snapshot_revision.snapshot;
    assert!(store.persist(&snapshot_conflict).is_err());
    drop(store);

    let store = open();
    assert_eq!(store.load().unwrap().unwrap(), initial);
    let mut pruned = initial;
    pruned.versions.clear();
    pruned.record_version(&Page::new("contract-b", "New revision", ""), "m-owner");
    store.persist(&pruned).unwrap();
    drop(store);
    assert_eq!(open().load().unwrap().unwrap(), pruned);
}
