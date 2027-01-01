# Spec 0809: Incremental remote save confirmation

## Purpose and scope

Close the main R31 performance recommendation. Add an authorized
`GET /api/v2/workspace/confirmation?since=<revision>` endpoint returning compact
workspace metadata (without pages), page order, only page payloads changed
after the caller's cursor, collaboration cursor and `reset_required`. The
remote save worker now requests this incremental confirmation after a v2 page
PATCH and reconstructs the confirmed workspace from its base plus changed
pages, falling back to a full workspace GET only when reset is required or a
page is missing. Ordinary remote PATCH confirmation no longer downloads the
entire 10 MiB workspace.

## Evidence used

- R31 §10.3: a ~1 KiB page PATCH forced a ~9.88 MB full workspace confirmation
  GET; 100 saves projected ~988 MB of confirmation traffic.
- R31 recommendation: ordinary confirmation carries revision, affected
  entities and a sync cursor; full snapshot is reserved for gaps/recovery.
- `src/server/handlers/shared.rs`, `crates/ion-model/src/workspace.rs`,
  `crates/ion-client/src/pages.rs`, `src/ui/remote_worker.rs`,
  `src/ui/apply/remote.rs`.

## Acceptance criteria

- **Given** a page save since base revision, **then** confirmation contains
  metadata, page order, only the changed page(s), cursor and `reset_required =
  false`; reconstructing from base equals the full workspace with coherent
  digest.
- **Given** synthetic/structural changes (reorder/trash marker/full replace),
  deletions or unreadable/missing changed pages, **then** `reset_required` is
  true and `apply_to` returns `None`, triggering full workspace fallback.
- **Given** the remote worker saves a page, **then** it uses the incremental
  endpoint on success and falls back to full workspace only when required; a
  failed confirmation still sets the existing read-retry pending state without
  resending the PATCH.
- **Given** authorization, **then** the endpoint uses projected readable
  workspace pages/metadata.
- **Given** API route policy/OpenAPI, **then** the route is registered as a
  read-content GET route.

## Test scenarios

- `tests/client.rs::incremental_workspace_confirmation_reconstructs_saved_workspace`
- Existing full remote suite (81 tests) including PATCH confirmation and
  structural reset/fallback behaviors.

## Plan and task list

1. Add `WorkspaceConfirmation` model type with reconstruct/fallback semantics.
2. Add server confirmation endpoint, policy entry and client method.
3. Route remote worker SavePage confirmation through it with full fallback.
4. Run client/remote tests and commit docs.

## Verification

- Green: incremental confirmation reconstructs exact workspace; synthetic
  reorder requests reset; all 81 remote transport/UI tests pass.
