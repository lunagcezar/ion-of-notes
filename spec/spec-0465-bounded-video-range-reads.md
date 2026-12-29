# Spec 465 — Bounded video range reads outside the server lock

## Purpose and scope

Resolve twelfth-review finding R12-08 (previously R8-07). The HTTP video blob
handler previously acquired the workspace mutex, authenticated, then read the
complete video object (up to 50 MiB) and copied the requested slice while still
holding the lock. This spec introduces an authorized immutable media descriptor,
a bounded `ContentStore::read_range` contract with efficient memory and local
file adapters, releases the workspace mutex before content metadata/range
reads, and performs the bounded read outside the lock on a blocking task.
Authorization and content identity remain resolved under the lock.

## Evidence

- `src/server/web/http.rs` obtained `state.server.lock_or_log()`, called
  `guard.read_video_file(&id)` (full object) and sliced `bytes[start..=end]`
  inside the guard.
- `tests/web.rs` range test only asserted HTTP 206; it did not measure bytes
  read or lock contention.

## Acceptance criteria

- Given a range request, then at most the requested bytes are read from the
  content backend and the response carries the exact slice and content range.
- Given a range read blocks in the content backend, then an unrelated
  workspace request can complete without waiting for the media read (the
  workspace mutex is not held).
- Given a shared content store is configured, then range reads use its bounded
  `read_range` capability; given local files are configured, then seeking reads
  only the requested range.
- Given authentication fails or the page is unreadable, then authorization
  still fails before any content bytes are read.
- Given ticket-based browser playback, ticket redemption and blob binding
  continue to work.

## Test scenarios (written before implementation)

1. `tests/web.rs` `media_video_range_reads_are_bounded_and_release_the_server_lock`:
   counting/blocking `ContentStore` fixture records read bytes, blocks
   `read_range`, verifies a concurrent `/api/v2/workspace` request succeeds
   while the media read waits, then verifies 206 body and read-bytes count
   equals the requested slice (1024) rather than the 512 KiB object.
2. Existing `media_video_blob_streams_with_range_and_auth` covers auth, ticket
   reuse/binding, invalid range and full response headers.
3. `tests/cluster.rs` `local_content_store_keeps_uploads_scoped_and_bounded`
   adds `LocalContentStore::read_range` slicing and missing-object checks.
4. `tests/architecture.rs` and media/cluster suites remain green.

## Design

- `ContentStore` adds `read_range(workspace_id, upload_id, offset, len)` with a
  default bounded fallback; `InMemoryContentStore` slices under its object map
  lock without cloning the object, and `LocalContentStore` seeks and reads at
  most `len` bytes.
- `AuthorizedVideoMedia` holds immutable MIME/filename and either the shared
  content-store handle/workspace/id or local path, resolved by
  `WorkspaceServer::authorized_video_media` while holding the workspace lock.
- `media_blob` drops the server guard after resolving auth, authorization and
  descriptor; obtains total length and parses the range outside the lock; and
  calls `read_range` in `spawn_blocking`, mapping missing/invalid/backend
  errors explicitly.

## Plan / tasks

- [x] Add failing bounded-read/lock-release test and observe red.
- [x] Add bounded content-store range contract and local/in-memory adapters.
- [x] Resolve authorized media descriptor under lock and stream bounded reads
  outside the lock.
- [x] Update review ledger, spec index, changelog and docs.
- [x] Run web/cluster/media tests and quality gates.
