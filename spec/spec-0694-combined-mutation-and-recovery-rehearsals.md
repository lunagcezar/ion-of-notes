# Spec 0694: Combined mutation, restart and recovery rehearsals

## Purpose and scope

Add integrated rehearsals across the R20 failure modes: keyed block, comment
and video upload mutations replayed after a SQLite restart, together with the
existing failover page create, offline CRDT merge, MLS pending-save reopen and
clean catalog refresh tests.

## Evidence used

- R20-01/02/03/04/09/10 reproductions and fixes in specs 0681–0690.
- Existing `tests/remote.rs`, `tests/e2ee_sharing.rs` and `tests/crdt.rs`
  integration suites.

## Acceptance criteria

- **Given** a SQLite-backed server and keyed block/comment/upload requests,
  **when** the server restarts and the same requests are replayed, **then** the
  stored responses replay and durable storage contains one block, one comment
  and one video upload.
- **Given** the existing failover, offline merge, pending-save reopen and
  recovery tests, **then** they remain green in the same gate.
- **Given** a clean SQLite profile, **then** pending MLS saves and stale device
  recovery are exercised without relying on process-global memory.

## Test scenarios

- `tests/remote.rs`:
  - `failover_create_page_after_lost_commit_ack_is_idempotent`
  - `keyed_mutation_replay_covers_block_comment_and_upload_after_restart`
- `tests/e2ee_sharing.rs`:
  - `mls_refresh_reconciles_pending_save_after_credentials_reopen`
  - `mls_history_retention_marks_stale_device_for_recovery_and_readmits_it`

## Verification

- `cargo test --test remote`
- `cargo test --test e2ee_sharing`
