# Spec 0758: Stable upload stage identity and original attachment reconciliation

## Purpose and scope

Close R28-05 and R28-07. Composite comment submissions now own stable
operation ids for the upload create and complete stages, so a reconstructed
client that retries after a truncated creation response replays the committed
upload instead of creating a second one. The submission also retains the
original send-request fingerprint and attachment digest. A retry whose local
file changed after the server already accepted the bytes reconciles the stored
send intent by its original fingerprint and completes without a residual
pending identity or capacity failure.

## Evidence used

- R28-05: upload creation response truncated after the server committed; a
  rebuilt client used a new automatic create identity and duplicated the
  upload.
- R28-07: retry reread local file bytes; after the file changed, `/send`
  fingerprint reconciliation used the new bytes, left the old pending intent
  and blocked at capacity.
- `src/client/comments.rs`, `crates/ion-client/src/lib.rs`,
  `CommentSubmission` stage progress (specs 0744/0749/0752).

## Acceptance criteria

- **Given** a comment submission whose upload-creation response is lost after
  the server committed, **then** a reconstructed client retry reuses the
  submission's create operation id, obtains the original upload and creates
  exactly one upload and one comment.
- **Given** a submission whose `/send` response was lost after the server
  accepted the original bytes and the local file is modified before retry,
  **then** the retry reconciles the original pending send fingerprint, clears
  that pending intent and completes one upload/comment without capacity
  failure.
- **Given** the server upload is still pending and the local file changed
  after upload creation, **then** the client fails closed instead of sending
  different bytes to the existing upload.
- **Given** upload completion retries, **then** the submission's stable
  complete operation id is used and repeated completion remains idempotent.
- **Given** existing direct upload-helper callers, **then** their bounded
  attachment cache and pending-identity behavior remains compatible.

## Test scenarios

- `tests/remote.rs`:
  `reconstructed_client_reuses_upload_creation_identity_after_lost_response`
- `tests/remote.rs`:
  `attachment_change_after_accepted_send_reconciles_original_intent`
- Existing R27 staged send/complete, reconstructed submission, composite
  retry, protected-cache and idempotent completion regressions.

## Plan and task list

1. Add red regressions for truncated upload creation across a reconstructed
   client and for a changed local file after an accepted send at capacity 1.
2. Add stable create/complete operation ids to `CommentSubmission`, explicit
   upload create/complete client methods, request fingerprint retention and
   fingerprint-based pending reconciliation.
3. Preserve the first attachment digest; block sending changed bytes while an
   upload is still pending; run remote/client suites and update docs/changelog/
   index.

## Verification

- Green: both new regressions pass; the reconstructed-client upload count is
  one and the changed-file retry leaves zero pending identities and one
  comment/upload; existing R27 upload/comment regressions remain green.
