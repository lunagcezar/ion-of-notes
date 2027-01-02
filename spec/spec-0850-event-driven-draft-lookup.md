# Spec 0850: Remove private draft-storage reads from stable render frames

## Purpose and scope

Close R33-09. Make E2EE conflict-draft and pending-copy lookup event-driven
with per-page lookup state and one-shot copy index checking, and cache the
device-local draft key. Stable frames perform zero private credential/blob
reads.

## Evidence used

- R33 reproduction: one unchanged page with absent draft caused ten private
  reads across ten frames.
- Existing per-frame hooks from specs 0829/0845.

## Acceptance criteria

- **Given** a stable E2EE editor after conflict resolution, **then** ten
  rendered frames cause zero private storage reads.
- **Given** new page/unlock/explicit refresh lifecycle events, **then** lookup
  state resets so drafts are checked again once.
- **Given** MLS device-local draft key, **then** it is cached per lifecycle
  and not re-read every frame.

## Test scenarios

- `tests/ui.rs::e2ee_conflict_draft_survives_restart_encrypted_and_clears_on_resolution`
  extended with counting `CredentialStore` asserting zero reads over 10 stable
  frames.

## Plan and task list

1. Add draft lookup states and one-shot copy-index check; invalidate on
   explicit refresh/lifecycle.
2. Cache local draft key in E2EE state.
3. Verify zero private reads in stable frames and commit.

## Verification

- Updated UI regression passed with 0 private reads across 10 stable frames
  after conflict resolution cleanup.
