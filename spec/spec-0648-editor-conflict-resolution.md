# Spec 0648 — Resolve encrypted editor conflicts

## Purpose and evidence

R19-05 found that after a revision conflict the desktop editor kept the draft
but offered no way out: refresh stayed disabled while dirty, automatic save
stopped and closing failed.

## Scope

Expose explicit conflict resolution for the edited encrypted page:

- compare the local draft with the remote version;
- save the local draft as an independent new encrypted page;
- reload the remote version after explicit confirmation.

On a 409 save conflict the editor fetches the current remote catalog while
preserving the draft, so the comparison and reload actions use the real remote
version.

## Acceptance criteria

- Given a conflict discovered on save, when the conflict refresh completes,
  then both the local draft and the confirmed remote version are available and
  the draft remains visible.
- Given a conflict, when **Compare versions** is selected, then the UI shows
  local and remote titles/content separately.
- Given a conflict, when **Reload remote version** is selected, then
  confirmation is required; confirming discards the draft and shows the remote
  version.
- Given a conflict, when **Save draft as new page** is selected, then the
  original page keeps the remote snapshot, a new private encrypted page holds
  the local draft, and closing persists that new page without overwriting the
  remote page.
- A non-conflicting refresh still preserves drafts typed while it was pending.

## Test scenarios

1. New headless loopback test
   `encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
   covers compare, confirmed reload and save-as-new-page across two conflicts,
   verifying exact encrypted page revisions and titles.
2. Existing refresh and close tests remain green.

## Plan

1. Preserve any draft with differing local/remote snapshot during catalog
   merge, including conflict-triggered refreshes.
2. Fetch a fresh catalog after a 409 save conflict so remote resolution data is
   real.
3. Render conflict controls and comparison panel in the editor view.
4. Verify with real HTTP and headless egui frames.

## Verification

Red: the conflict refresh discarded the local draft because it only retained
drafts edited after the job started, leaving no conflict/controls. Green: the
two-conflict UI test passes, reload keeps revision 2, save-as-new-page stores
two encrypted pages with exact titles and the original revision 3.
