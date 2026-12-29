# Spec 0649 — Share only a saved confirmed encrypted revision

## Purpose and evidence

R19-07 inspected that the encrypted access panel only checked for an
in-flight job. `update_encrypted_permission` cloned the active draft, so
granting access while typing could publish unconfirmed local content.

## Scope

Sharing actions require the selected page to have no pending draft, no
conflict/error and no active job. The panel shows the confirmed revision that
will be shared. Permission mutations use the confirmed remote snapshot instead
of the draft, while edits made during an unrelated job remain local drafts.

## Acceptance criteria

- Given an edited encrypted page with an unsaved draft, when the access panel
  is open, then the confirmed sharing revision is shown and sharing controls
  are disabled with a prompt to save first.
- Given an applied access change, then the newly shared ciphertext contains the
  saved confirmed revision and not older or in-progress draft content.
- Given a conflicting or failed editor state, then access changes are
  suspended until resolved.
- Given an access job is running while the user edits, then the job publishes
  the confirmed snapshot and the later local edit remains a draft.

## Test scenarios

1. New headless loopback test `encrypted_sharing_requires_a_saved_confirmed_revision`
   opens a page, types a draft, verifies sharing is blocked before save, saves
   revision 2, grants view access to a prepared recipient and decrypts the
   resulting revision 3 snapshot as `Share base draft`.
2. Existing sharing session tests continue to cover explicit saved pages.

## Plan

1. Guard `update_encrypted_permission` against dirty/conflicting/busy state and
   clone `entry.remote`.
2. Show the confirmed sharing revision and prompt in the access panel.
3. Wrap share controls in an enabled UI gated on confirmed clean state.
4. Verify through headless frames and real HTTP MLS mutation.

## Verification

Red: the previous access panel allowed interaction while dirty and copied
`entry.page`. Green: the UI blocks the recipient dropdown until save, then
publishes exactly saved revision 2 as MLS revision 3; the owner decrypts the
shared snapshot and sees `Share base draft`.
