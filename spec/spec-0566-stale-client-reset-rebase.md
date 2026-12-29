# Spec 566 - Stale-generation client reset rebasing and offline edit preservation

## Purpose and scope

Close the stale-generation client boundary: previously a client whose
checkpoint generation was retired had to discard its local CRDT document and
reload the server snapshot, losing local block text edits made against the old
generation. `CrdtSession` and the desktop recovery path now rebuild from the
server checkpoint snapshot and rebase local block text edits onto it, then send
the rebased edits with the new generation.

## Acceptance criteria

- `CrdtSession::rebase_after_reset(server_update, generation, base_page, local_page)`
  builds a fresh document from the checkpoint snapshot, records the new
  generation and returns `CrdtResetRebase { server_page, page, edits }`.
- For every block present in the base, local and remote snapshots, unchanged
  local blocks keep remote content; locally changed blocks preserve their local
  text over the reset snapshot; untouched remote block changes and page
  metadata/structure remain authoritative.
- Each rebased block edit carries a Yrs update computed against the rebuilt
  document with the new generation; applying those updates to the server with
  the new generation succeeds and converges.
- Desktop `recover_crdt_reset` captures the local workspace page and last
  committed baseline before resetting, applies the merged page to the workspace,
  keeps the server snapshot as the last-committed baseline, rebases comments
  and rows, and dispatches rebased edits with the new generation.
- `ServerMessage::CrdtReset` and generation-mismatched `CrdtSync`/`CrdtUpdate`
  results all use the recovery path; a stale update rejected with
  "generation changed" triggers a detailed sync whose reset result is rebased
  instead of silently dropped.
- Existing checkpoint reset, UI CRDT, realtime and cluster tests remain green.

## Test scenario

- `tests/ui_crdt.rs::stale_generation_client_rebases_offline_edit_after_checkpoint_reset`:
  client edits one block offline against generation 0; server checkpoint resets
  generation while changing the title and a second block; stale sync requires
  reset; `rebase_after_reset` preserves the offline first block and the remote
  second block/title; rebased update applied with the new generation yields the
  converged server page.

## Implementation

- `src/ui/crdt.rs`, `src/ui.rs`: `CrdtResetRebase`, `CrdtRebasedEdit` and
  `CrdtSession::rebase_after_reset` with recursive block text merge helpers.
- `src/ui/apply.rs`: `recover_crdt_reset` used by `CrdtReset` and reset-required
  `CrdtSync` messages.
- `src/ui/apply/remote.rs`: reset-required `CrdtSync`/`CrdtUpdate` results use
  recovery; stale update errors request fresh detailed sync.
- `tests/ui_crdt.rs`: checkpoint reset offline edit rebase regression.

## Verification

- Focused suites passed: SQLite 17, CRDT 17, cluster 56, docs 12, UI CRDT 10.
- `scripts/powershell/quality.ps1` passed: core 612, desktop 191 (803 gate tests), fmt,
  clippy and docs checks.
- Default `cargo test --locked --all-targets` passed 854 tests.
- External suites with disposable PostgreSQL 16.16 / Redis passed:
  `multi_node_postgres` 53, `postgres_store` 1, `redis_limits` 1; all three
  clippy feature matrices passed.

## Residual limitations

Rebasing preserves local block text edits and uses local text for same-block
conflicts; non-text structure/property/row edits made offline against a retired
generation still resolve to the authoritative checkpoint snapshot.
