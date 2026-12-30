# Spec 0696: Preserve offline text ordering across REST snapshot reseeds

## Purpose and scope

Fix the CRDT ordering defect exposed by the final R20 remote-merge gate: a REST
snapshot reseed replaced changed text by deleting the whole range and inserting
the replacement, which moved a concurrent offline append before the new remote
text. Also make the headless remote CRDT tests deterministic by targeting the
end of the field, waiting for the initial sync result, and gating the encrypted
editor test on the snapshot endpoint introduced by spec 0683.

## Evidence used

- Final default gate failure of
  `remote_offline_text_edit_merges_with_concurrent_remote_edit`: the server
  stored `" TabletServer Overview"` instead of `"Server Overview Tablet"`.
- Reproduced against `replace_page_snapshot` in `src/server/crdt.rs` before
  the minimal-edit change and reproduced deterministically in
  `tests/crdt.rs::rest_snapshot_reseed_preserves_offline_append_order`.
- Spec 0683 endpoint change (`/api/v2/e2ee/catalog/snapshot`) and the existing
  spec 0679 offline retry/merge test.

## Acceptance criteria

- **Given** a synced client whose block reads `Overview`, **when** the client
  appends ` Tablet` while offline and a remote REST update changes the server
  block to `Server Overview`, **then** retrying the offline CRDT update projects
  and syncs `Server Overview Tablet` on the server and client.
- **Given** a remote desktop CRDT test, **when** the initial sync request has
  been observed, **then** the test waits until no CRDT sync remains in flight
  before editing, and typing targets the end of the field with End and Text in
  separate frames.
- **Given** the encrypted editor refresh test, **when** a manual refresh is
  gated, **then** the middleware intercepts `/api/v2/e2ee/catalog/snapshot`.
- **Given** the full default and core gates, **then** all tests and clippy
  checks pass.
- **Given** the final clean commit, **when** the Android package is rebuilt,
  **then** the manifest, directory, archive and extracted APK hashes match and
  the extracted APK passes TalkBack instrumentation on the physical SM-X230.

## Test scenarios

- `tests/crdt.rs`: `rest_snapshot_reseed_preserves_offline_append_order` (red
  before the fix: `" TabletServer Overview"`; green after).
- `tests/remote.rs`:
  - `remote_offline_text_edit_merges_with_concurrent_remote_edit`
  - `remote_crdt_update_failure_is_retried_until_saved`
  - `encrypted_editor_refresh_preserves_typing_during_manual_refresh`

## Plan and task list

1. Add the deterministic CRDT snapshot-reseed ordering test and observe it
   fail against the delete-all/reinsert implementation.
2. Apply a minimal character edit during snapshot reseed so existing character
   identities and concurrent insertion anchors survive.
3. Stabilize the remote test harness and update the snapshot endpoint gate.
4. Run targeted repetitions, the full gates, and update docs, changelog and
   the spec index.
5. Rebuild the Android package from clean final commit `3640ac2`, verify the
   directory/archive/extracted APK, and repeat SM-X230 TalkBack instrumentation.

## Verification

- Red before the fix: `rest_snapshot_reseed_preserves_offline_append_order`
  produced `" TabletServer Overview"`; green after the minimal diff.
- `remote_offline_text_edit_merges_with_concurrent_remote_edit` passed 10/10
  consecutive runs; `cargo test --test crdt` and `--test remote` passed.
- `cargo test --all-targets`, `cargo test --all-targets --no-default-features`,
  both clippy commands, `cargo fmt --check`, and the test/docs check scripts
  passed.
- Final package rebuilt from clean commit
  `3640ac292ae7eeb6ca6ff80712cc4c0c2b8e4d5c`: archive SHA-256
  `bab85295b5b02ba9c63843c8a0821136477ce0ebf0d6a5d88e7fc6caf2f02525`, APK
  SHA-256 `0336fb2a398c7f58be529b25279be6ec8dbff11dac392a8f5ace90f15f2428d9`.
- Extracted APK installed on SM-X230 (`RXGL80HHHSP`): TalkBack instrumentation
  `PASS`, including Settings/General, Projects switch, Share open/close, to-do
  toggle and block focus with `mInputShown=true`; device restored with TalkBack
  disabled and instrumentation removed.
