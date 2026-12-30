# Spec 0709: Collaborative recovery and draft conflict UX

## Purpose and scope

Consolidate the desktop recovery/conflict experience after R21: surface
peer-conflict and stale/recovery states through both the editor banner and the
accessibility status, preserve local drafts, and keep compare/save-as-new/
reload conflict actions available. Pending-save recovery and stale catalog
entries no longer look like ordinary saved pages.

## Evidence used

- R21-02/R21-03/R21-09 fixes and the existing encrypted editor conflict UI.
- Roadmap 0709.

## Acceptance criteria

- **Given** an MLS save conflict, **then** the editor enters the existing
  conflict state with Compare versions, Save draft as new page and Reload
  remote version actions while retaining the local draft.
- **Given** a selected encrypted entry in stale, recovery-required or conflict
  state, **then** the accessibility status announces that state instead of
  "All encrypted changes saved" and editing is disabled for stale/recovery.
- **Given** the editor render, **then** stale entries show the localized
  last-available-version banner and TalkBack reflects the same state.

## Test scenarios

- `tests/remote.rs`: existing encrypted editor conflict resolution test.
- `tests/accessibility.rs`: encrypted editor projection test.

## Plan and task list

1. Extend accessibility status projection with selected entry conflict/stale/
   recovery state.
2. Keep the render banner, localized strings and conflict actions consistent.
3. Run accessibility/remote tests and update docs/changelog.

## Verification

- `cargo test --test accessibility` passed with encrypted projection/actions.
- Existing `encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  covers compare/reload/save-as-new draft preservation.
