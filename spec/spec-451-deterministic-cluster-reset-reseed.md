# Spec 451 - Deterministic independent cluster reset reseeds

## Purpose and evidence

Resolve R11-02. Independent reset recovery reused a deterministic generation
client id while deleting Yrs map entries in `HashMap` iteration order. Nodes
with identical old state could generate different operation streams under the
same Yrs client identity, and divergent old histories could reuse one
generation client id.

## Acceptance criteria

- Yrs map deletions during generation replacement are emitted in sorted key
  order (structure, properties, rows), making equivalent states produce
  deterministic updates.
- Generation client ids include a deterministic fingerprint of the old
  document state (state vector plus canonical root values), so divergent node
  histories do not reuse one generation client id while identical histories
  still produce identical reset documents.
- Two-node event-log reset with multiple blocks, properties and rows converges:
  same-baseline nodes have identical state vectors and pre-reset clients
  converge; divergent-baseline nodes get distinct generation client ids.

## Test scenarios

- `tests/cluster.rs`: two-node forced event-log reset with rich page content
  (blocks, properties, data-source rows); state vectors match; pre-reset
  baseline syncs to the exact snapshot once.
- `tests/cluster.rs`: one node receives a CRDT update before reset while the
  other does not; reset generation client ids differ.

## Plan

- [x] Sort map deletion keys before replacement.
- [x] Fold a canonical old-document fingerprint into generation client ids.
- [x] Add clustered reset convergence and divergent-identity regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster divergent_nodes_use_distinct_generation_ids_after_event_log_reset` showed both nodes reusing the same new generation client id `{4915806475077746}`.
- Green, the same test passes after folding canonical old-document fingerprints into generation ids; `two_node_event_log_reset_converges_rich_page_documents` passes with identical state vectors and pre-reset baseline convergence.
- Structure/property/row map deletions are now emitted in sorted key order, and identical old histories still derive identical deterministic generation ids.
