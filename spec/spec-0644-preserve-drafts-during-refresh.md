# Spec 0644 — Preserve local encrypted drafts during remote refresh

## Purpose and evidence

R19-01 reproduced a silent edit loss in the desktop encrypted editor: a remote
refresh started before the user typed could complete afterwards and replace the
projection containing the newer draft. Closing then saved the older content as
a new revision.

## Scope

Separate the last confirmed remote snapshot from the active local draft in the
encrypted editor, track an edit generation, and merge refresh results without
discarding edits made while the request was in flight. A refresh result that
also changed the remote page records an explicit conflict while retaining the
draft. Conflict-resolution controls follow in spec 0648.

## Acceptance criteria

- Given an open encrypted page, when a manual refresh is pending and the user
  edits its title, then the completion of that refresh keeps the edited title.
- Given the same flow for the scheduled refresh, when the response arrives
  after an edit, then the newer draft remains selected and visible.
- Given a refresh that returns different server content than the snapshot the
  draft is based on, when the response arrives, then the editor records a
  conflict and keeps the local draft.
- Given a permission/access refresh that completes after an edit, when the
  application closes, then the edited content is persisted and can be decrypted
  exactly after reopening.
- Given a refresh and a save race, when close waits for both, then the newest
  draft content and revision are durable.

## Test scenarios

1. `encrypted_editor_refresh_preserves_typing_during_manual_refresh`
2. `encrypted_editor_close_preserves_edit_during_refresh_and_save`
3. Existing remote encrypted close test remains green.

## Plan

1. Add `remote` snapshot and editor `edit_generation` state.
2. Record the generation in refresh jobs and merge loaded entries with local
   drafts on completion.
3. Mark a conflict when remote content changed underneath a draft.
4. Verify with real loopback HTTP and headless egui frames.

## Verification

Red: the new refresh regression failed because the completion replaced the
title with the older remote content and saved that content. Green: the merged
projection keeps the draft, marks only genuine concurrent remote changes as
conflicts and persists the typed title.
