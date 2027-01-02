# Spec 0846: Idempotent pending-copy recovery after restart

## Purpose and scope

Close R33-03 restart requirements. Persist an index of pending encrypted
conflict copies so a restarted editor restores the copy draft, saves it once,
and clears recovery records only after durable copy confirmation. If the copy
was already persisted before crash but cleanup was interrupted, restart clears
records without duplicating the page or resurrecting the original conflict.

## Evidence used

- R33 recommendation lifecycle ConflictDraft -> CopyPrepared -> CopyPending ->
  CopyCommitted -> OriginalDraftRemoved.
- Durable pending-copy APIs from spec 0845.

## Acceptance criteria

- **Given** pending copy record and no persisted copy, **then** restart
  restores copy draft, saves it once with expected revision, and cleans pending
  index + original conflict draft.
- **Given** persisted copy plus stale pending record after crash, **then**
  restart cleans records without creating a duplicate or restoring conflict.
- **Given** copy confirmation, **then** original conflict draft removal occurs
  in the same cleanup path and retries on failure.

## Test scenarios

- `tests/remote.rs::encrypted_pending_conflict_copy_resumes_idempotently_after_restart`

## Plan and task list

1. Add durable pending copy index and editor restore/insertion of copy draft.
2. Clean committed copy records + original conflict draft; avoid restoring
   conflict draft for pending/committed original page.
3. Verify both pre-save restart and post-save crash recovery, commit.

## Verification

- Remote regression passed: restart restored pending copy, saved exactly two
  encrypted pages total, cleared pending index and original draft; second
  restart with stale pending record after durable save kept two pages and
  cleared records idempotently.
