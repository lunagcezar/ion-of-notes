# Spec 445 - Order cluster Change and CrdtUpdate replay

## Purpose and evidence

Resolve R10-02. On a remote `Change` event the cluster handler called
`sync_cluster_state()`, which loaded the latest durable workspace revision,
reseeded the page from that snapshot, and then replayed a later `CrdtUpdate`
already reflected in the snapshot, duplicating or misplacing text. Lazy page
seeding also reused the history-preserving generation client id for a
different document construction history.

## Acceptance criteria

- Given a paused node B and a node A REST change followed by a CRDT update in
  one catch-up page, when B pulls both events, then B's CRDT document and
  workspace match A exactly once and an old client converges on sync.
- Remote REST changes replicate the exact generation replacement transition
  through the cluster event/publication path instead of re-seeding from the
  latest durable snapshot.
- Lazy page seeding and history-preserving generation reseeding use distinct
  Yrs client-id namespaces.

## Test scenarios

- `tests/cluster.rs`: two-node paused catch-up combining REST edit and
  subsequent CRDT update; state vectors and projected text match; baseline
  client converges.
- `tests/crdt.rs`: lazy seed client id differs from history-preserving
  generation id at the same page revision.

## Plan

- [x] Plan generation reseeds before clustered persistence and include their
  replacement updates in a cluster Change event.
- [x] Apply remote replacement updates in event order before syncing durable
  workspace metadata, then apply later CRDT updates.
- [x] Separate lazy-seed and generation-seed client ids and add regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster paused_node_replays_rest_change_then_crdt_update_without_duplication` failed because node A and node B state vectors diverged after catch-up.
- Green, `cargo test --locked --no-default-features --test crdt --test cluster` (44 passed).
- REST commits plan history-preserving generation docs before persistence and publish `ChangeWithReseed` with exact base64 replacement updates; catches up by applying those updates in order before syncing latest workspace metadata, then applies following `CrdtUpdate` events. Lazy seeding uses a distinct client-id namespace from history-preserving generations.
