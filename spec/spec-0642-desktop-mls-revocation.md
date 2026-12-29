# Spec 0642 — Desktop device revocation and explicit MLS rotation

## Purpose and evidence

Specs 0640 and 0641 rotate MLS exporter keys on grants and removal. The
device revocation API already accepts a trusted same-member signature, and
the desktop shows device status. Expose confirmed device revocation from
Encryption settings and give full-access members an explicit page rekey
action.

## Acceptance criteria and test scenarios

- Given a trusted desktop and another enrolled device of the same member,
  when the user confirms revocation, then the desktop signs the request
  and the directory shows the revoked device. Opening confirmation alone
  leaves the device active.
- Given a current group roster, when a full-access device rotates the key,
  then OpenMLS issues a self-update commit, the atomic page epoch changes
  and both remaining devices derive the same new key. The previous epoch
  cannot open the new snapshot.
- Given a revoked group leaf, when a full-access device requests rotation,
  then the editor removes stale leaves and delivers the new epoch to the
  remaining devices.

## Plan

Reuse the authenticated device operation and the MLS page transaction. Test
device revocation through the settings UI and MLS delivery through the
existing client integration. No new startup or socket seam is introduced.

## Verification

Red: the explicit rekey test observed the old epoch after a request without
a roster change. Green: the remaining reader applied the self-update and
opened the re-encrypted page. The test also checks the old checkpoint and
the next epoch after grant revocation. The headless settings test verifies
the confirmation step. A real HTTP recipient test verifies that the desktop
publishes the package under the authenticated account even without cached UI
identity.

The all-targets suite passed with loopback access. Formatting and both
Clippy configurations passed.
