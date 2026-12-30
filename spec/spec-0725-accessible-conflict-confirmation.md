# Spec 0725: Confirmed accessible encrypted conflict resolution

## Purpose and scope

Close R23-02: an accessibility activation of Reload remote version immediately
discarded the conflicting draft, bypassing the confirmation used by the
graphical editor. Centralize conflict actions so graphical and accessibility
surfaces share compare, request-reload, confirm-reload, cancel and save-copy
intents.

## Evidence used

- R23-02 reproduction through the AccessKit action on a real listener.
- Specs 0713/0715 encrypted conflict save/lock policy.

## Acceptance criteria

- **Given** a conflicting encrypted draft, **when** Reload remote version is
  activated through accessibility, **then** the local draft and conflict stay
  present and the confirmation prompt/actions become available.
- **Given** the confirmation is cancelled, **then** the local draft remains
  and the prompt clears.
- **Given** Confirm reload remote version is activated, **then** only then is
  the draft discarded and the remote version loaded.
- **Given** the graphical editor, **then** it invokes the same centralized
  conflict methods.

## Test scenarios

- `tests/remote.rs`:
  `encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  (extended with AccessKit request/cancel assertions)

## Plan and task list

1. Add compare/request/confirm/cancel methods on the encrypted editor.
2. Add AccessKit compare, confirm and cancel targets and tree nodes.
3. Reuse the same methods in the graphical conflict UI.
4. Run remote/accessibility suites; update docs.

## Verification

- The extended real-listener conflict test passes: accessible reload preserves
  the draft and exposes confirmation; cancel keeps the draft.
