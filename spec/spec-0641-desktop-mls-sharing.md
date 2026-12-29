# Spec 0641 — Desktop MLS sharing and device recovery

## Purpose and evidence

The encrypted editor in spec 0638 can edit legacy private snapshots. The
atomic MLS contract in spec 0640 can carry the group and grants. Connect them
so the desktop can publish verified recipient packages, grant access, open
shared pages and rotate keys after removal.

## Acceptance criteria and test scenarios

- Given an authenticated recipient without the original workspace key,
  when they enable shared pages, then the desktop enrolls or reuses their
  device and publishes a KeyPackage. A subsequent Welcome lets them open
  exactly the pages in their device groups.
- Given an unlocked owner editing a private page, when they grant a member
  view, edit or full access, then the editor converts the saved revision to
  MLS and records the new group state before sending it. Revocation removes
  every leaf that lost access. Device revocation can be reconciled from a
  remaining manager device.
- Given a commit that succeeds after the issuing desktop loses its response,
  when the device restarts and retries, then it resumes the same signed
  mutation and keeps its MLS state at the accepted epoch.
- Given an editor with view access, when it opens shared pages, then it can
  inspect the content. Edit and full access enable title and text editing
  subject to the server's current revision and epoch.

## Plan

Use released OpenMLS machinery for loading, joining, rotating and exporting
keys. Keep the delivery controller behind the credential and client ports.
Exercise the two-profile journey and the desktop surfaces. Run the HTTP
route and pending-save smoke checks through the real loopback adapter.

## Verification

Red: the two-profile test could not import the desktop sharing controller.
Green: the recipient publishes a package without the workspace key, joins,
edits, and loses access after the owner's rotation. The test drops the first
advance response after commit and verifies that reopen observes one transition
at the accepted epoch. The headless editor also exercises the Share control
and a verified-device grant.

Formatting, desktop and core Clippy, and the all-targets test suite with
loopback access passed.
