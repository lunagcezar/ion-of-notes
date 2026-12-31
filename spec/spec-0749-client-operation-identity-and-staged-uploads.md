# Spec 0749: Client operation identity, staged uploads and bounded cache

## Purpose and scope

Close R26-03, R26-04, R26-05, R26-06 and R26-07. Replace indiscriminate HTTP
path invalidation with explicit logical operation slots, require matching
effective idempotency keys for pending completion, retain upload ownership
across independent comment submissions, resume upload stages after lost send
or complete responses, and keep every attachment-cache index bounded and
consistent.

## Evidence used

- R26-03: interleaved block append duplicated Block A; read update removed a
  pending reaction identity and retry toggled the reaction off.
- R26-04: two comment submissions sharing a file removed the first upload
  mapping after B completed and retry A created a third comment.
- R26-05: truncated send/complete responses left two uploads for one comment.
- R26-06: an explicit submission with the same content removed an automatic
  pending identity because completion ignored the effective key.
- R26-07: `CommentAttachmentCache::order` retained keys after completion.
- Specs 0733, 0735, 0736, 0739, 0743, 0744 and 0748 client/persistence work.

## Acceptance criteria

- **Given** pending block append A and successful independent append B,
  **then** A's pending identity remains and retry A replays instead of
  duplicating A.
- **Given** pending reaction and successful read update, **then** the read
  update does not supersede the reaction; retry reaction replays and preserves
  one reaction.
- **Given** comment state resolve -> reopen -> resolve, **then** same-field
  slots supersede the stale resolve intent while read/reaction slots remain
  independent.
- **Given** automatic pending A and explicit operation B with the same request
  fingerprint, **then** B's completion requires key B and leaves A pending;
  retry A replays A and total comments are two, not three.
- **Given** two interleaved attached comments using the same file, **then**
  pending reference tracking keeps the upload until all dependent intents
  resolve; both comments and exactly one upload exist.
- **Given** a truncated send or complete response, **then** the same
  `CommentSubmission`/upload resumes from its recorded stage and creates one
  upload and one comment.
- **Given** repeated insertion/removal/eviction, **then** attachment cache
  entries, upload index and order queue stay synchronized and bounded.

## Test scenarios

- `tests/remote.rs`:
  `independent_block_append_and_reaction_survive_interleaved_successes`
- `tests/remote.rs`:
  `explicit_operation_identity_does_not_complete_an_automatic_pending_intent`
- `tests/remote.rs`:
  `interleaved_attached_comment_submissions_keep_distinct_intents_and_upload`
- `tests/remote.rs`:
  `lost_send_or_complete_response_resumes_the_same_composite_upload`
- Existing comment lifecycle, composite submission and pending-budget tests.

## Plan and task list

1. Replace path-based pending supersession with explicit operation slots and
   key-matched completion/removal; add reference metadata for uploads.
2. Keep attachment cache uploads referenced by pending comment intents, remove
   only unreferenced uploads, and synchronize LRU order on insert/remove.
3. Add staged upload progress (created/content sent/completed) and resume from
   server status after lost send/complete responses; use total upload
   cardinality in regressions.
4. Run client/remote/UI comment tests; update docs/changelog/index.

## Verification

- Red reproductions: interleaved block/reaction, explicit key isolation,
  interleaved attachments and lost send/complete uploads.
- Green: all new remote regressions pass; client pending budget tests pass.
