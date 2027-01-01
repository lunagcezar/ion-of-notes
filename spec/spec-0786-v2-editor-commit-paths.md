# Spec 0786: Reduce legacy PATCH/full-replace paths in the editor

## Purpose and scope

Close the remaining legacy write-path finding from R30. The desktop edit
planner, remote worker save/replace commands and workspace reset now use the
versioned v2 client endpoints (`PATCH /api/v2/pages/{id}` and
`PUT /api/v2/workspace`) instead of the legacy v1 PATCH/full-replace methods.
The legacy client and server routes remain for API compatibility, but the
editor has one versioned write contract with v2 headers and pending identity.

## Evidence used

- R30 review: `src/ui/edit_queue.rs` and `src/ui/remote_worker.rs` still sent
  editor saves through legacy `PATCH /api/pages/{id}` and
  `PUT /api/workspace` while structural/domain operations already used v2.
- `tests/ui.rs::execute_plan_uses_patch_for_one_page_and_put_for_replace`.

## Acceptance criteria

- **Given** a single-page incremental edit commit, **then** the request uses
  `PATCH /api/v2/pages/{id}` and carries the `Ion-Of-Notes-Version` header.
- **Given** a full-replace commit, **then** the request uses
  `PUT /api/v2/workspace` with the v2 version header.
- **Given** the remote worker saves a page or replaces a workspace, **then** it
  uses the same v2 endpoints.
- **Given** workspace reset, **then** it uses the v2 replace endpoint.
- **Given** legacy v1 API consumers, **then** their existing routes continue
  to work unchanged.

## Test scenarios

- `tests/ui.rs::execute_plan_uses_patch_for_one_page_and_put_for_replace`
  (updated to assert v2 paths and headers).
- `tests/ui.rs::commit_report_preserves_acknowledged_pages_and_failed_request`
  (rejected path uses the v2 page endpoint).
- Existing remote retry and UI edit/close/regression suites.

## Plan and task list

1. Update the editor commit-planner regression to require v2 paths and headers
   and observe the red legacy-path result.
2. Switch edit planner, remote worker page save/replace and workspace reset to
   the v2 client methods.
3. Run UI/remote edit suites and commit docs.

## Verification

- Red observed: committed single-page update still targeted `/api/pages/p-home`.
- Green: planner/report tests pass against `/api/v2/...` paths with version
  headers; remote structural retry and immediate duplicate UI regressions stay
  green.
