# Spec 562 - Content-aware baseline COPY reuse for reparsed blocks

## Purpose and scope

Close the documented full-scope COPY fallback: baseline reuse previously only
recognized unchanged blocks by shared `Arc` payload identity, so a newly parsed
workspace (PUT/import/JSON round trip) still serialized every block even when
its stored fields matched the persisted baseline. Baseline matching now also
compares stored block content while ignoring child rows.

## Acceptance criteria

- Given a persisted workspace and a full-snapshot replacement whose workspace
  was reparsed into new `Arc` payloads, when a block's stored fields equal the
  baseline block, then PostgreSQL stages `NULL` JSON for that block and reuses
  the existing `workspace_blocks` JSON bytes (including non-canonical but valid
  stored bytes).
- Changed fields still serialize normally and update the stored row; moved
  positions/parents still update their row columns while preserving unchanged
  JSON when the block payload matches.
- `Block::shares_payload` remains the fast identity path and
  `Block::same_stored_payload` performs the content comparison excluding
  `children` (stored in separate block rows).
- Existing copy-on-write baseline reuse regression remains green.

## Test scenarios

- Red: `tests/multi_node_postgres/persistence.rs::postgres_full_snapshot_reparsed_blocks_reuse_baseline_json`
  failed because the reparsed unchanged block row was re-serialized and lost
  intentionally non-canonical trailing whitespace.
- Green: the same test passes after content-aware baseline matching; the
  changed block updates its JSON and the loaded workspace matches the candidate.

## Implementation

- `crates/ion-model/src/block.rs`: `Block::same_stored_payload` compares all serialized
  block fields except `children`, with a payload-identity fast path.
- `src/store/postgres/workspace.rs`: full-scope COPY staging uses the
  content-aware check for the baseline lookup.
- `tests/multi_node_postgres/persistence.rs`: reparsed-workspace baseline
  regression.

## Verification

Focused PostgreSQL regression (red then green) plus existing baseline test,
fmt, clippy and the required PostgreSQL suite gate.

## Residual limitations

Pages still serialize their metadata JSON on each full snapshot; only block
payloads use baseline JSON reuse. Truly changed or new blocks serialize once.
