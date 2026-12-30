# Spec 0730: MLS-aware conflict copy capability

## Purpose and scope

Close R23-07: accessibility offered Save draft as new page during conflict even
when the workspace content key was unavailable (for example an MLS-only
recipient), creating a private draft that could not be saved. Expose one
explicit private-copy capability used by the projection, action dispatch and
graphical UI.

## Evidence used

- R23-07 static inspection of encrypted conflict rendering/accessibility.
- Specs 0715/0725 conflict save policy and accessible conflict flow.

## Acceptance criteria

- **Given** an unlocked workspace with a conflicting local draft, **then**
  Save draft as new page is offered and works.
- **Given** an MLS-only or otherwise locked workspace without the content key,
  **then** the capability is false, accessibility exposes a disabled action
  node (no target), action dispatch returns false and the editor method refuses
  to create a private copy.
- **Given** graphical rendering, **then** it uses the same capability check.

## Test scenarios

- Existing encrypted conflict UI/accessibility tests and the new capability
  check in `tests/accessibility.rs`/remote conflict regression.

## Plan and task list

1. Add `can_save_as_private_copy(unlocked)` and enforce it in
   `save_conflict_draft_as_new_page`.
2. Expose `can_save_as_copy` in the accessibility projection and dispatch.
3. Use the same check in the graphical conflict UI.
4. Run accessibility/remote suites and update docs.

## Verification

- Capability is exposed in the accessibility projection; disabled nodes carry
  no action target and execution returns false without the key.
