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
    let collab = CollabState::new();
    store
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let identity = ClusterMutationIdentity {
        id: "snapshot-outcome-operation".into(),
        member_id: "__workspace_snapshot__".into(),
        fingerprint: "conformance-fingerprint".into(),
    };
    workspace.name = "Applied during conformance".into();
    workspace.bump_version();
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
        store
            .load_mutation_outcome(&workspace.settings.id, &identity.member_id, &identity.id)
            .expect("load outcome"),
        Some(outcome)
    );
}
