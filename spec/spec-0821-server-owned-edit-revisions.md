# Spec 0821: Server-owned monotonic edit revisions

## Purpose and scope

Close R32-02. Workspace replacement must not accept a client-supplied
`edit_revision` regression. The server owns token evolution: unchanged
existing pages keep their persisted revision, modified pages advance from the
persisted revision, newly created/recreated pages start at server policy (`0`),
and any stale PATCH token is rejected.

## Evidence used

- R32 reproduction where replacing the current workspace with a historical
  page carrying `edit_revision = 0` regressed the token and accepted a stale
  PATCH that overwrote restored content.
- Centralized revision path from spec 0796.

## Acceptance criteria

- **Given** a replacement with unchanged content, **then** the persisted page
  edit revision is preserved regardless of incoming token.
- **Given** a replacement with modified content and any incoming revision
  (previous, equal, higher, extreme), **then** the server stores persisted+1
  and rejects stale PATCH tokens.
- **Given** a newly created/recreated page, **then** its revision is
  normalized to server policy `0`.

## Test scenarios

- `tests/client.rs::workspace_replace_keeps_server_owned_edit_revisions_monotonic`
- Existing page revision, full snapshot and replacement tests.

## Plan and task list

1. Add content comparison ignoring `edit_revision` on `Page`.
2. Normalize revisions centrally in the mutation boundary using the persisted
   baseline, not incoming equality.
3. Verify red/green token rejection and commit.

## Verification

- Red regression: replacement returned `edit_revision = 0` instead of `2` and
  accepted stale PATCH.
- Green: replacement advances to `2`, stale token PATCH fails and restored
  title remains.
