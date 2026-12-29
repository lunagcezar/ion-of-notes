# Spec 606 — Optional E2EE workspace mode and local ciphertext cache

## Scope and evidence

ADR-029 defines optional E2EE workspaces. This spec adds the first concrete
storage boundary: an explicit workspace content mode, per-page keys derived
from a workspace content key, encrypted page blobs accepted only in E2EE mode,
revision checks, rejection of plaintext content routes, and a local-only
ciphertext cache that never writes plaintext pages.

## Acceptance and tests

- Given a workspace content key, then HKDF-SHA256 derives a deterministic
  per-page key bound to workspace/page ids; a page key for one page does not
  decrypt another page or workspace; AES-256-GCM page blobs contain no page
  title/id/key plaintext and reject tampering/wrong key/wrong AAD.
- Given `EncryptedLocalStore`, then saving/loading/deleting a page persists
  only encrypted JSON metadata/blob with private files/directories (`0600`/
  `0700` on Unix), validates safe page ids, rejects another workspace/page
  lookup and leaves no plaintext on disk.
- Given an empty conventional workspace, then `PUT /api/v2/e2ee/mode` with
  `{"mode":"e2ee"}` switches it, `GET /api/v2/e2ee/mode` reports the mode, and
  switching is rejected while plaintext pages/versions/comments/uploads/
  databases/assets exist; switching back is rejected while encrypted pages
  exist.
- Given E2EE mode, then plaintext content routes (`workspace`, pages, blocks,
  search, export, databases/views, comments, templates, CRDT/sync, uploads and
  media) return `400 validation_error`, while E2EE endpoints work.
- Given encrypted page endpoints, then `GET /api/v2/e2ee/pages`, `GET
  /api/v2/e2ee/pages/{id}`, `PUT` and `DELETE` store opaque blobs only; PUT
  validates blob structure and `expected_revision` conflicts with `409`;
  responses never contain plaintext or keys.
- Given docs, API contract/data model/security/requirements and spec catalog
  are updated.

## Test scenarios

`tests/e2ee_workspace.rs`: page key derivation/round-trip/tamper/wrong page/
workspace, local ciphertext file inspection/permissions/delete, server mode
switch and plaintext-route gating, encrypted page CRUD/revision conflict and
mode-switch preconditions.

## Plan

Add `WorkspaceContentMode` to settings, content-key/HKDF/AES-GCM page helpers
and encrypted page DTOs in `ion-model`, local ciphertext cache in `src/e2ee.rs`,
E2EE mode/page routes plus plaintext-route gating, docs and tests.
