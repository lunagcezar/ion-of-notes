# Spec 0752: Composite operation integrity, protected upload cache and idempotent completion

## Purpose and scope

Close R27-04 through R27-08. Supersession now requires a completed operation
to cover all slots of an older pending intent so multi-field comment changes
retain their reaction recovery. The attachment cache protects uploads
referenced by pending operations and applies backpressure instead of evicting
them. Upload submission progress is written directly into the owning
`CommentSubmission` at each transition, authoritative upload status reconciles
and releases intermediate send/complete intents, and completed uploads are
explicitly marked so repeated completion returns the existing record without
a new workspace revision or domain event.

## Evidence used

- R27-04: multi-field read+reaction intent was superseded by later read-only
  update, retry toggled reaction off and overwrote read state.
- R27-05: cache eviction under 256-entry pressure evicted a referenced upload
  and retry duplicated the comment.
- R27-06: failed send response left submission state `Prepared`; rebuilt
  client created a second upload.
- R27-07: reconciled send left a pending intent and max-entry=1 blocked
  completion.
- R27-08: retry of confirmed comment called `/complete` again, adding a
  workspace revision/event.
- Specs 0744, 0749 and client pending/composite upload architecture.

## Acceptance criteria

- **Given** pending composite comment state `{read, reaction}` and a later
  successful read-only update, **then** the composite pending entry is kept,
  retry replays it, and server state retains reaction and later read value.
- **Given** a pending comment references upload U, **then** cache pressure
  never evicts U; unprotected entries are evicted or new uploads receive
  `AttachmentCacheLimit` backpressure when all entries are protected.
- **Given** upload creation/send/complete fails after the server accepted the
  previous stage, **then** the owning `CommentSubmission` already records the
  created/content-sent/completed upload and a reconstructed client resumes
  without a duplicate upload.
- **Given** authoritative GET shows content sent or upload completed, **then**
  the corresponding intermediate pending mutation intent is reconciled and
  released before the next stage; capacity=1 does not block recovery.
- **Given** upload `completed=true`, **then** client skips `/complete` and
  server `/complete` returns the existing record without workspace mutation
  or `FileUploadCompleted` notification; repeated confirmed comment retry does
  not bump the workspace revision.

## Test scenarios

- `tests/remote.rs`:
  `multi_field_comment_state_retry_preserves_composite_intent`
- `tests/remote.rs`:
  `protected_attachment_cache_entries_survive_capacity_pressure`
- `tests/remote.rs`:
  `reconstructed_client_resumes_submission_and_releases_intermediate_intents`
- `tests/remote.rs`:
  `confirmed_comment_retry_does_not_complete_upload_again`
- Existing comment/upload/client/pending-budget regressions.

## Plan and task list

1. Restrict pending supersession to completed slots covering all older slots.
2. Add protected cache capacity/backpressure and synchronized insertion/removal.
3. Write submission progress through owning fields and reconcile pending
   binary/complete intents from authoritative upload status.
4. Add explicit `FileUpload.completed`, make server completion idempotent and
   client skip redundant completion.
5. Run remote/client/comment tests; update docs/changelog/index.

## Verification

- Green: all four new R27 regressions pass alongside existing remote/client/
  comment suites; protected uploads survive 256-entry pressure, reconstructed
  submissions use one upload, pending entries return to zero and repeated
  completion keeps the workspace revision unchanged.
