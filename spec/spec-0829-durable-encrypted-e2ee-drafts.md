# Spec 0829: Durable encrypted persistence of E2EE conflict drafts

## Purpose and scope

Close R32 E2EE draft durability. Persist unresolved encrypted conflict drafts
as ciphertext-only private blobs keyed by workspace/member/page with the
workspace content key and per-page derived key. Restore them when the desktop
editor loads pages after restart/suspension, mark the entry conflicted, and
delete the stored draft after explicit resolution.

## Evidence used

- R32 E2EE guarantees: draft survival across unexpected close, Android suspend
  recovery, private persistence and explicit resolution.
- Existing `encrypt_page_content`/`decrypt_page_content` and private blob
  credential-store port.

## Acceptance criteria

- **Given** an unresolved encrypted conflict draft, **then** it is stored as
  ciphertext in the private credential store without plaintext titles/blocks.
- **Given** app/editor restart with the same key/store, **then** the draft is
  restored and the editor enters explicit conflict state.
- **Given** explicit reload/save-copy resolution, **then** the stored draft is
  removed and no longer restored.
- **Given** corrupt metadata/ciphertext, **then** restore fails closed with an
  error rather than plaintext fallback.

## Test scenarios

- `tests/e2ee_workspace.rs::encrypted_conflict_draft_storage_is_private_ciphertext_and_round_trips`
- `tests/ui.rs::e2ee_conflict_draft_survives_restart_encrypted_and_clears_on_resolution`
- `tests/remote.rs::encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  (extended with durable-draft persistence/removal assertions).

## Plan and task list

1. Add encrypted conflict-draft store/load/delete helpers in `e2ee`.
2. Track persisted draft fingerprints in the E2EE editor, restore eligible
   entries after catalog load, and clean up resolved drafts.
3. Add storage/restart/remote assertions and commit.

## Verification

- Storage round trip passed, payload contains no plaintext, corrupt payload
  rejected and delete removes entry.
- UI restart regression restored conflicted draft, compared remote/local, and
  cleared private storage on confirmed reload.
- Extended remote encrypted conflict test passed with persistence and cleanup
  assertions.
