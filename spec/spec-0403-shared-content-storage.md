# Spec 403 — Shared content-storage adapter

## Purpose and evidence

Uploaded media currently lives in a node-local `uploads_dir`, so a file
uploaded through one node cannot be served by another and a multi-node backup
could omit content. ADR-023 requires one workspace-scoped content port.

## Acceptance criteria

- `ContentStore` exposes workspace-scoped `put`, `get`, `len`, `delete` and
  `list`; IDs reject traversal/empty values.
- `LocalContentStore` stores atomic files under `<root>/<workspace>/` and keeps
  workspaces isolated; `InMemoryContentStore` provides the deterministic shared
  adapter for the two-node harness.
- `WorkspaceServer::use_content_store` routes upload write, video read, upload
  length, pruning and rollback cleanup through the store instead of the local
  uploads directory.
- A video uploaded through node A is readable through node B when both share a
  content store and synchronized workspace metadata, and a restarted node still
  reads it.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `local_content_store_keeps_uploads_scoped_and_bounded`,
  `two_nodes_share_revisions_uploads_access_and_restart_recovery`.

## Design

Add `src/cluster/content.rs` with the port and two adapters. Store content by
`(workspace_id, upload_id)` so shared deployments cannot cross-read another
workspace. `WorkspaceServer` keeps its existing local path when no content store
is attached, preserving single-node behavior and tests.

## Plan / tasks

- [x] Add the content port and local/in-memory adapters.
- [x] Route server upload operations and rollback/pruning through the port.
- [x] Verify two-node upload and restart reads.
- [x] Commit the spec.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster` — content
  scoping and two-node/restart upload reads pass.
- Limitation: production object-store (S3-compatible) adapter is not included;
  the port supports the local shared-volume adapter and deterministic harness
  adapter. Shared object store remains an operator integration gate.
