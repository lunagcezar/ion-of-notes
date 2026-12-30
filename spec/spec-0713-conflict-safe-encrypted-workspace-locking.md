# Spec 0713 — Conflict-safe encrypted workspace locking

## Purpose and evidence

R22-01 reproduced a lock request saving a conflicted desktop draft against
the refreshed remote revision. The workspace must preserve both versions
until the user makes an explicit conflict-resolution choice.

## Acceptance criteria

- Given an unresolved encrypted-page conflict, when the user requests a
  workspace lock, then the workspace stays open and reports the conflict.
  The local draft and the remote content and revision remain intact.
- Given a normal draft, when the user requests a lock, then the existing
  save-before-lock behavior still applies.

## Test scenarios and plan

1. Extend the real Axum desktop conflict regression to click Lock workspace
   after comparison and check both versions before choosing to reload.
2. Route the lock through the editor's conflict state before initiating a save.
3. Run the remote editor suite. The regression drives the native UI adapter
   and a live listener, which covers the persistence seam for this change.

## Verification

The targeted test failed before the fix because the lock initiated a save
and displayed the generic pending-save message in place of the conflict.
It passed after the guard, including preservation of both titles and the
original remote revision. The loopback listener required permission in
the sandbox.

`cargo test --locked --test remote encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page -- --nocapture`


The workspace all-targets suite passed every target except the documentation
index checks while the spec was in progress. After updating the index,
`cargo test --locked --test docs` passed all 21 checks. Formatting and Clippy
passed for the desktop and server-only feature profiles. The server-only
manifest still emits the existing unused `url` dependency warning.
