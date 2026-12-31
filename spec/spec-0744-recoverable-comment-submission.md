# Spec 0744: Recoverable composite comment submission with attachments

## Purpose and scope

Close R25-03: a comment with an attachment is a composite operation (create
upload, send bytes, complete upload, create comment). When the comment
creation response was lost, retrying the public upload+comment sequence
created a new upload id, changing the comment request body and idempotency
fingerprint and creating a duplicate comment. Composite submissions now retain
an explicit operation id and confirmed upload, and completed uploads are reused
by the public attachment helper until comment creation succeeds.

## Evidence used

- R25-03 reproduction: first upload and comment committed, truncated 2xx
  caused retry to create another upload and a second comment.
- Specs 0733, 0734, 0735, 0736, 0739, 0743 client identity lifecycle.

## Acceptance criteria

- **Given** a composite submission whose comment response is lost, **then**
  retrying the submission or the public upload+comment methods reuses the
  confirmed upload id and operation identity.
- **Given** the retry, **then** the server replays the original comment and
  exactly one comment plus one upload exist.
- **Given** a `CommentSubmission`, **then** its operation id, confirmed upload,
  attachment, resulting comment and state survive repeated calls; completed
  submissions return the cached comment without a new request.
- **Given** successful comment creation or reconciliation, **then** the cached
  upload mapping is released so a later intentional identical comment can use a
  fresh upload.
- **Given** the remote worker retries the public upload+comment sequence,
  **then** the confirmed-upload cache and retained pending comment identity
  replay the original comment.

## Test scenarios

- `tests/remote.rs`:
  `composite_comment_submission_retries_without_duplicate_upload_or_comment`
  (both `CommentSubmission` and direct public helper sequence).

## Plan and task list

1. Add the red truncated-comment-response composite retry regression.
2. Add `CommentSubmission` with explicit operation id and upload/comment state;
   add explicit-key v2 request support.
3. Cache confirmed comment uploads by content/page/filename within a bounded
   client cache, reuse on retry and remove on comment success; keep the remote
   worker on the public helper path so its retries retain both upload and
   pending comment identity.
4. Run remote/client/UI comment tests; update docs/changelog/index.

## Verification

- Green: remote test passes with one comment and one confirmed upload for both
  submission and direct helper retries.
