# Spec 0763: Immutable attachment content identity for recovered uploads

## Purpose and scope

Close R29-03. A composite submission stores the original attachment cache key,
content digest and length from the first read. Recovering an upload whose send
was already accepted no longer registers that old upload under the identity of
a changed local file, so a later independent comment selecting the new file
creates a new upload with the new bytes.

## Evidence used

- R29-03 reproduction: 25-byte file A accepted with lost send response, local
  file replaced by 35-byte B, upload recovery cached A under B's key, second
  comment attached A instead of B.
- `src/client/comments.rs` `CommentSubmission` stage progress.

## Acceptance criteria

- **Given** a recovered upload whose local file changed, **then** cache
  insertion/removal uses the original page/filename/bytes key, never the new
  file key.
- **Given** a subsequent independent comment with the new file, **then** a new
  upload is created and the server receives the new bytes.
- **Given** the original upload is referenced, **then** its stored content
  remains the original bytes.
- **Given** the server upload is still pending and local content changed,
  **then** the client fails closed rather than sending changed bytes.

## Test scenarios

- `tests/remote.rs`: `recovered_upload_cache_keeps_original_content_identity`
- Existing attachment recovery/change tests.

## Plan and task list

1. Retain original cache key, content digest and content length in the
   submission.
2. Compare both digest and length before sending changed bytes to a pending
   upload.
3. Add regression reading both upload bodies from the server upload store.

## Verification

- Green: original upload contains A bytes, second upload contains B bytes and
  the second comment references the new upload.
