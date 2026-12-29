# Spec 279 — Recover after the workspace operation worker stops

## Purpose and evidence

Review finding R4-03 identified that an unexpected worker stop only showed an
error and a close button. The visible draft was not offered for export and the
profile was not verified or reopened through the temporary-workspace recovery
infrastructure.

## Acceptance criteria

- Given a workspace operation worker that stops before returning its handles,
  then the editor enters an explicit recovery view.
- Given the visible draft, then the user can export a recovery copy before
  reopening the profile or closing the window.
- Given an unsaved visible draft, then reopening the profile requires an
  exported copy; closing explicitly offers to discard unsaved changes.
- Given a reopen request, then the desktop reopens the profile through the
  session adapter, verifying durable storage and falling back to temporary
  recovery mode when storage is unavailable.

## Test scenarios

Panic the operation worker through a store whose load fails after a rejected
write, render the stopped-worker view, export the visible draft and verify the
exported page, then reopen the profile and verify the durable title. The
default suite also covers the temporary-workspace recovery path.

## Plan

- [x] Observe the stopped-worker view without recovery controls.
- [x] Preserve the visible draft and add export, reopen and explicit close.
- [x] Reuse the profile verification and temporary-workspace recovery path.
- [x] Run the focused regression and full suite.

The worker-stop regression first failed because the stopped view exposed no
export or reopen recovery. With the recovery controls, the exported draft kept
the visible page and reopening restored the durable profile. The default Cargo
suite passed.
