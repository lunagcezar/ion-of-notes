# Spec 559 - Clustered projection deltas, baseline COPY reuse and in-place CRDT generation updates

## Purpose and scope

Close the three remaining live performance residuals from R15/R16:

1. Alternating nodes reloaded the complete coherent workspace/collaboration
   snapshot because aggregate revision markers differed.
2. Full-scope PostgreSQL snapshot staging serialized every block JSON even when
   copy-on-write blocks were unchanged from the last persisted baseline.
3. CRDT authoritative replacements copied the complete Yrs history into a new
   generation document for every replacement.

## Acceptance criteria

### Incremental projection delta

- `ClusterDocumentStore::load_cluster_projection_delta(previous, known_page_markers)`
  defaults to `None` for adapters without per-page markers.
- PostgreSQL reads page content/block aggregate markers in the same
  repeatable-read transaction as the projection metadata, returns markers with
  `load_cluster_projection`, and implements the delta loader: only changed or
  added pages (with their block trees), removed page ids, metadata head, page
  order and collaboration (only when its marker changed) are returned.
- `WorkspaceServer` caches page markers, applies deltas atomically, updates the
  persisted workspace baseline, invalidates markers for locally written scopes
  (`Page`/`Block`/`Pages`; `MetadataOnly` keeps them; `Full` clears them), and
  falls back to a complete coherent snapshot whenever a delta is unavailable or
  inconsistent.
- Regressions: `postgres_projection_delta_loads_only_changed_and_removed_pages`
  covers single changed page, no-op delta and removed page; the clustered
  benchmark asserts peer-invalidated reads use page deltas with zero full
  snapshot loads.

### Baseline COPY reuse

- `Block::shares_payload` detects copy-on-write payload sharing.
- `ClusterDocumentStore::persist_cluster_documents_fenced_scoped_baseline`
  accepts an optional previous workspace; PostgreSQL stages `NULL` JSON for
  blocks sharing the baseline payload and joins the existing `workspace_blocks`
  row to reuse its JSON while still updating moved positions/parents.
  New or changed blocks serialize normally; missing-row failure remains
  fail-closed via the table constraint.
- The server passes its persisted baseline for full-scope writes and the
  benchmark uses the previous candidate baseline.
- Regression `postgres_full_snapshot_baseline_reuses_unchanged_block_json`
  verifies untouched block JSON bytes are preserved and changed blocks update.

### In-place CRDT generation updates

- `CrdtStore` tracks whether a document has ever been observed by a client or
  persisted state (`preserve_history`) and whether it is a generation document.
- Documents never observed by a client and existing generation documents apply
  authoritative replacements in place under their existing client id and
  monotonic clock, avoiding the full-history encode/decode copy. A lazily
  seeded document that a client already synchronized still moves once to a
  fresh history-preserving generation client id for stale-client convergence.
- Prepared replacements remain atomic: an in-place document is removed from the
  active map until commit; an error restores it or a failed persistence leaves
  the page to seed lazily after recovery.
- Regression `unsynced_and_generation_documents_reseed_without_copying_history`
  proves unsynced replacement and subsequent client-observed replacement keep
  the generation client id while text converges; existing stale-client,
  unicode, lazy-seed and repeated-replacement tests remain green.

## Design

Store types and PostgreSQL adapters: `src/store.rs`,
`src/store/postgres/{snapshots,workspace,cluster_documents}.rs`,
`crates/ion-model/src/block.rs`. Server marker/delta logic:
`src/server/{cluster.rs,persistence.rs,server.rs}`. CRDT state:
`src/server/crdt.rs`. Benchmark instrumentation: `tests/postgres_perf.rs`.

## Verification

Required PostgreSQL suite plus focused persistence/CRDT tests pass; fmt,
clippy matrices, docs and the benchmark reruns recorded by spec 560 pass.

## Residual limitations

Page deltas rely on content-based page markers; adapters without marker support
fall back to full coherent snapshots. Full-snapshot baseline reuse applies only
when desired blocks share payloads with the supplied baseline (copy-on-write
server paths); newly parsed explicit blocks still serialize once. Synced CRDT
documents retain history required for stale-client convergence; explicit
history checkpoint/compaction would change the client resync protocol and is
not required because repeated in-place updates retain bounded history.
