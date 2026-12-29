# Spec 608 — E2EE sharing, MLS groups, revocation and key rotation

## Scope and evidence

ADR-029 requires page-level MLS groups that follow effective page permissions
and rotate keys on membership changes. This spec implements OpenMLS page
groups per device (create, KeyPackage, add/Welcome, commit processing,
application messages, membership removal, epoch exporter key), enforces page
shares on E2EE page/attachment routes and verifies that removed devices cannot
decrypt post-revocation content.

## Acceptance and tests

- Given a device identity, then an MLS group is created with a deterministic
  workspace/page group id, Ed25519 basic credential `member:device`, and an
  initial epoch exporter key; generating a KeyPackage and adding the device
  emits commit+welcome; the joining device gets the same epoch key and can
  decrypt application messages.
- Given a second add, then existing members process the commit, all active
  members derive the new epoch key and old epoch key differs; after removing a
  device, remaining members derive a new key, the removed device is inactive
  and cannot decrypt subsequent messages, and member credentials no longer
  include it.
- Given a welcome for another page group or a non-member, then joining the
  wrong page fails and decrypting/encrypting after removal fails; page groups
  cannot be duplicated.
- Given E2EE pages/attachments, then GET/list follow page read shares, PUT/PATCH
  requires write/share access, chunks follow read access; owner can grant
  Edit to a member (write succeeds), then set Access::None and reads/writes
  return `403`; list projections hide unreadable pages/attachments.
- Given docs/spec catalog, API/security/requirements/changelog are updated.

## Test scenarios

`tests/e2ee_sharing.rs`: full MLS two/three-device lifecycle, wrong page/non-
member/duplicate checks, authenticated server share grant/revoke for pages and
attachments including chunk reads and list filtering.

## Plan

Add `MlsDevice`, `MlsGroupWelcome`, `MlsProcessed` in `ion-model::e2ee` using
OpenMLS with `PURE_CIPHERTEXT` and ratchet-tree Welcome extension; apply page
ACL checks/filtering to E2EE page and attachment handlers; add tests/docs.
