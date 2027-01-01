# Spec 0759: Desktop and worker ownership of comment submissions

## Purpose and scope

Close R28-06. Desktop local mode and the remote worker no longer compose
`upload_comment_attachment()` with a separate `create_comment_v2()` call.
The application retains one `CommentSubmission` per comment intent (workspace,
page, input and attachment path), local mode executes it through
`submit_comment_submission`, and the remote worker receives the pending
submission and returns the updated submission with every result. A lost
response therefore keeps the upload/comment operation identity and progress in
the application state across retries and transport/client replacement instead
of creating a second upload or comment.

## Evidence used

- R28-06: `src/ui/apply/comments.rs` and `src/ui/remote_worker.rs` still used
  the public upload helper plus automatic comment create, so a truncated comment
  response followed by retry/reconstruction produced two comments and two
  uploads.
- Existing `CommentSubmission` stage progress and identity contracts (specs
  0744, 0749, 0752, 0758).

## Acceptance criteria

- **Given** a desktop local comment submission with an attachment, **then**
  the client creates/resumes one `CommentSubmission` keyed by intent and only
  records the confirmed upload and comment after success.
- **Given** a local comment attempt fails after an upload or comment was
  already accepted by the server, **then** retrying the same intent reuses the
  retained submission, upload id and operation id without duplicates.
- **Given** a remote comment submission, **then** the worker executes the
  supplied `CommentSubmission` and returns its updated state with both success
  and failure results; the application retains failures for retry and removes
  the entry only after comment success.
- **Given** a client/transport is replaced while a failed submission remains,
  **then** the retained submission can resume on the replacement client.
- **Given** a queued comment result arrives twice or the upload is already in
  the workspace, **then** uploads are deduplicated by id and comments are
  projected once.

## Test scenarios

- Existing `tests/remote.rs` composite/reconstructed upload and comment
  regressions from specs 0744/0749/0752/0758 exercise the shared submission
  path used by both desktop transports.
- Source boundary guard: `src/ui/` no longer calls
  `upload_comment_attachment()` or `create_comment_v2()` directly.
- Existing desktop comment rendering/UI suite.

## Plan and task list

1. Add intent-keyed `comment_submissions` storage to the application.
2. Replace local helper calls with `submit_comment_submission`, retaining the
   submission on failure and deduplicating confirmed uploads.
3. Replace the worker command payload with a boxed `CommentSubmission`, execute
   it in the worker and return the updated submission with the result; update
   result application to retain failures and remove completed entries.
4. Run client/remote/UI comment tests and update docs/changelog/index.

## Verification

- Green: remote comment submission/reconstruction tests pass through the same
  `CommentSubmission` API; source boundary check confirms no direct
  `upload_comment_attachment`/`create_comment_v2` calls remain under `src/ui/`.
