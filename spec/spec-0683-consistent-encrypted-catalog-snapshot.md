# Spec 0683: Consistent encrypted catalog snapshot and cursor

## Purpose and scope

Close R20-04. The desktop loaded encrypted pages with separate list calls and
then read a catalog cursor, so a peer write between the list and cursor read
could be skipped forever by later incremental polls. Add an atomic snapshot
route that returns pages, shared pages, directory state and the matching cursor
from one server read, and make full catalog loads use it.

## Evidence used

- R20-04 reproduction: client loaded revision 1, peer wrote revision 2, client
  read the updated cursor and then saw no changes while displaying revision 1.
- Existing `EncryptedCatalogDelta` contract in `src/e2ee/catalog.rs`.

## Acceptance criteria

- **Given** an encrypted workspace, **when** the client requests
  `/api/v2/e2ee/catalog/snapshot`, **then** the response contains the cursor,
  accessible private encrypted pages, readable MLS shared pages, members,
  devices and active MLS packages from the same server state.
- **Given** a peer writes after a snapshot is taken, **when** the client polls
  the delta from the snapshot cursor, **then** the peer change is returned.
- **Given** a full catalog load in the desktop editor, **then** it uses one
  snapshot read and stores its matching cursor instead of list-then-cursor.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `encrypted_catalog_snapshot_pairs_pages_with_matching_cursor`
  - existing catalog delta test remains green.
- `tests/remote.rs`: `encrypted_editor_scheduled_refresh_uses_incremental_catalog`.

## Verification

- `cargo test --test e2ee_sharing`
- `cargo test --test remote encrypted_editor_scheduled_refresh_uses_incremental_catalog`
