# Spec 356 - Real page "Move to" action

Replace the placeholder "Move to" page action with a real hierarchy move:
move a page (and its subtree) under another permitted page, preserving
children, order and history, with authorization checked on both source and
destination.

## Purpose and scope

- Model/use-case: reparent a page to a new parent (or workspace root), reject
  self/descendant destinations (cycles), validate parent existence and update
  indexes/order/persisted parent atomically.
- Server API: authorization requires write access on the moved page and on the
  destination parent (or workspace permission for root); emit the appropriate
  change/sync/webhook event; reject unauthorized/unknown ids without leaking
  page existence.
- Client + UI: implement the page action submenu/window listing eligible
  destination pages (searchable, respecting permissions), wire it to the
  command/menu, show errors without mutating local state, and keep keyboard
  access.
- Keep breadcrumbs, subpage lists, sidebar placement, search indexing and
  version history consistent after the move.
- Out of scope: drag-and-drop reordering between pages, multi-page move,
  moving into a database/board row, cross-workspace move.

## Evidence

- `docs/review-findings.md` RF-C07 and `docs/requirements.md` list "Move to"
  among placeholder page actions.
- Existing page actions live in `src/ui/dialogs/page_actions.rs`; commands in
  `src/ui/commands.rs`; client pages API in `src/client/pages.rs`.
- Authorization conventions for nested resources and destination checks are in
  `docs/security/authorization.md` (see specs 115, 138).
- The model has page parent/children and `WorkspaceIndex`; `tests/model.rs`
  covers hierarchy invariants.

## Acceptance criteria

- Given a permitted page and a destination page where the user has write
  access, when "Move to" is confirmed, then the page's parent becomes the
  destination, its subtree stays intact, breadcrumbs/children/order reflect the
  move in memory and after reopen, and a sync/version entry records it.
- Given the destination is the page itself or one of its descendants, when the
  move is requested, then it is rejected with a validation error and nothing
  changes.
- Given the destination is another workspace or the user lacks write access,
  when the move is requested, then it is denied without revealing private page
  details; the source stays unchanged.
- Given the user opens "Move to" from page actions, then a searchable list of
  eligible destinations appears; choosing one fires the move, cancelling
  changes nothing, and failures show a localized error while retaining the
  dialog/page.
- Given the page has children, after the move they remain children of the moved
  page (not re-rooted) and subpage lists update accordingly.
- Given the move is performed over the remote client, when it completes or
  fails, the request runs off the UI thread with pending feedback and no
  destructive local mutation on failure.
- Given keyboard-only use, the destination list can be searched/selected and
  Escape cancels.

## Test scenarios (written before implementation)

1. `tests/model.rs`: reparent success, invalid parent, self/descendant cycle
   rejection, children/breadcrumb/index consistent after move.
2. `tests/authorization.rs`/`tests/moves.rs`: source/destination permissions,
   root move, unauthorized/nonexistent destination, no leakage.
3. `tests/web.rs` + `tests/collab.rs`: API contract, sync change/version and
   webhook event if applicable; remote client request test (`tests/remote.rs`).
4. `tests/ui.rs`/`tests/i18n.rs`: page action opens submenu/list, selection
   calls command, failure handling and localized copy.
5. Store round trip: JSON/SQLite (and PostgreSQL if enabled) preserves parent.

## Design

- Prefer an existing page update/move endpoint; add one minimal v2 route if
  none exists and document it in `docs/api-contract.md`. Resolve source and
  destination page access before mutation.
- Keep move logic in a model/use-case function so both v1/v2 and local/remote
  paths share invariants.
- Reuse page-picker/search widgets and the worker-backed remote operation
  pattern; do not block the frame on network.

## Plan

- [ ] Write failing model/authorization/API tests.
- [ ] Implement reparent invariant and client/server wiring.
- [ ] Implement the page action menu/picker and error states.
- [ ] Localize, update docs/requirements and review-findings status; run tests.

## Verification

- Model, authorization, web, remote and UI tests pass; move survives
  store round trip and restart; cycle/unauthorized cases leave state untouched.
