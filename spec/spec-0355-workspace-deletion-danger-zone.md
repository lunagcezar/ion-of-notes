# Spec 355 - Workspace deletion danger-zone flow

Enable and finish local workspace deletion in Settings. The danger-zone
description already promises "Permanently remove a local workspace from this
device" and a delete command exists, but the UI surface is not wired/usable.
Deliver a safe, accessible destructive flow with explicit typed confirmation.

## Purpose and scope

- Expose the Danger zone "Delete workspace" row in Settings for local
  workspaces only, with a confirmation dialog requiring the workspace name.
- On confirmation: flush pending edits, remove the workspace from the catalog
  and its local storage, keep other workspaces intact, and select a safe
  remaining workspace/profile (or show first-run state).
- Refuse remote/connected workspaces with an explicit explanation (server-side
  deletion is out of scope).
- Handle failures without partial catalog loss; disable actions while the
  operation runs; accessible keyboard/focus/labels; localized copy.
- Out of scope: server/workspace deletion API, bulk delete, undo/trash for
  whole workspaces.

## Evidence

- `src/ui/apply/settings.rs` handles `Command::DeleteWorkspace(id,
  confirmation)` through `CatalogChange::Delete`, and `src/ui/commands.rs`
  defines the command; `src/ui/settings_search.rs` lists the danger-zone row.
- `docs/review-findings.md` RF-C06: workspace deletion is disabled; decide
  destructive-flow semantics before enabling.
- Existing workspace lifecycle/ownership/recovery rules are in ADR-018 and
  specs 276–281, 298–300.

## Acceptance criteria

- Given a local workspace selected in Settings, when the owner opens Danger
  zone → Delete workspace, then a confirmation dialog asks for the exact
  workspace name and explains that local data will be permanently removed.
- Given the typed name does not match (case/whitespace trimmed per documented
  rule), when Confirm is attempted, then the action stays disabled or returns a
  validation error and nothing is deleted.
- Given the name matches (leading/trailing whitespace is trimmed), when the
  user confirms, then deletion runs through the ordered catalog operation;
  other remaining workspaces stay intact and become active. The last local
  workspace is intentionally kept (the danger-zone control stays disabled with
  an explanation) so the desktop always has an active store.
- Given the workspace is remote/connected, when Danger zone is shown, then
  Delete workspace is unavailable with an explanation that disconnecting does
  not delete server data.
- Given storage/catalog deletion fails, when it happens, then the failure is
  reported, the remaining catalog and current workspace stay usable, and no
  other workspace is affected.
- Given keyboard-only navigation or a screen reader, when the dialog opens,
  then focus enters it, Escape/Cancel closes without deleting, and labels are
  localized in every supported locale.

## Test scenarios (written before implementation)

1. `tests/app.rs`/workspace lifecycle tests: delete local workspace updates
   catalog/storage; pending edits drained; failed delete preserves state;
   reopening does not resurrect the workspace.
2. `tests/ui.rs`: danger-zone visibility, confirmation gating, remote refusal,
   focus/Escape behavior, localized strings.
3. `tests/i18n.rs`: all new/changed strings present in en/pt-BR/eo.
4. Failure injection for catalog/storage write as in existing recovery tests.

## Design

- Wire the existing command rather than inventing a second delete path; reuse
  the ordered session/catalog operation and recovery ownership from spec 280
  so deletion cannot race workspace switching.
- Keep the typed-name check in pure UI/application logic; pass the confirmed id
  to the catalog change. Never delete without an explicit confirmation value.
- Update `docs/requirements.md`, `docs/review-findings.md` status and any
  settings documentation.

## Plan

- [ ] Write failing tests for dialog logic, catalog deletion, failure and
  remote refusal.
- [ ] Implement the Settings danger-zone UI and confirmation dialog.
- [ ] Connect to ordered catalog/storage deletion with pending-edit drain.
- [ ] Add localization and docs; run UI/app/i18n/i18n checks.

## Verification

- Deletion round trip and failure tests pass; no stored workspace files remain
  for the deleted workspace; remote workspaces cannot be deleted; UI matrix
  and i18n suites pass.
