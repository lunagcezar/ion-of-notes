# Spec 0784: Typed shared comment-operation errors through the remote worker

## Purpose and scope

Close R30-10. Comment operation errors now carry a shared typed classification
(permanent vs retryable, with optional HTTP status and display message) instead
of crossing the remote worker as a plain string. Local and remote comment
failures therefore classify identically: permanent errors cancel/remove the
retained submission, retryable errors retain it for idempotent retry, and the
cancellation helper is shared by explicit cancellation and permanent-error
cleanup.

## Evidence used

- R30-10: `src/ui/remote_worker.rs` converted comment `ClientError`s with
  `to_string()`, so the application could not distinguish permanent validation
  failures from retryable ones, left permanent failures retained as unknown,
  and the public cancellation path was not shared with error cleanup.
- `src/client/comments.rs`, `src/ui/remote_worker.rs`,
  `src/ui/apply/comments.rs`, `src/ui/comment_submissions.rs`.

## Acceptance criteria

- **Given** any comment client error, **then** a shared
  `CommentOperationError` preserves permanent/retryable kind, status when
  available, and message.
- **Given** a remote create/update/delete/read comment failure, **then** the
  remote worker returns the typed error rather than a string.
- **Given** a permanent remote or local comment failure, **then** the pending
  submission is cancelled/removed instead of retained forever, the optimistic
  pending comment is removed, and the error message is shown.
- **Given** a retryable remote or local comment failure, **then** the
  submission is stored as outcome unknown and can resume with the same
  operation identity.
- **Given** explicit cancellation, **then** the same cancellation cleanup path
  removes the retained submission.

## Test scenarios

- `tests/client.rs`:
  `shared_comment_error_classification_separates_permanent_and_retryable`
- Existing local/remote comment submission and registry tests.

## Plan and task list

1. Add the shared classification regression and observe the missing contract.
2. Add `CommentErrorKind`/`CommentOperationError`, route remote worker comment
   results through it, and unify cancellation/retryable storage decisions in
   local and remote application paths.
3. Run client, remote and UI comment tests and commit docs.

## Verification

- Green: permanent API/not-found errors classify permanent; HTTP 503 and
  decode failures classify retryable with preserved status/message; remote
  comment result types use the typed error and permanent failures cancel the
  retained submission.
