# Spec 0640 — Atomic MLS page sharing and epoch rotation

## Purpose and evidence

ADR-029 and R18-07 require page permissions to move with the cryptographic
roster. Spec 0639 supplies persistent client group state and validates
published KeyPackages against trusted enrolled devices.

## Acceptance criteria and test scenarios

- Given a conventional ciphertext page from spec 0638, when its owner
  publishes an MLS transition, then the original revision is checked and
  the new ciphertext, grants, group commits and KeyPackage consumption
  are committed together. A rejected transition leaves all four unchanged.
- Given a viewer, editor or manager grant, when a trusted group device
  requests an operation, then view permits ciphertext reads, edit also
  permits signed current-epoch saves, and full access permits membership
  changes. Legacy writes cannot bypass the MLS route.
- Given removal of a member or revocation of a device, when the administrator
  commits removals, then a remaining client processes the commits and opens
  the rotated ciphertext. The previous exporter key cannot open it.
- Given a revoked or deleted participant awaiting rotation, when any client
  attempts a same-epoch write, then the server rejects it until the stale
  leaf is removed. A stale revision or epoch fails closed.
- Given an MLS transition with no durable acknowledgement, when its signed
  operation is retried, then the operation is identifiable without applying
  its commit twice.

## Plan

Exercise signed typed operations through the local server, SQLite reopen and
loopback HTTP. Use the existing candidate collaboration commit and route policy.
Keep the application server blind to MLS secrets, and verify actual group
membership on the client before accepting an exporter key.

## Verification

Red: the managed-page test could not build before the signed delivery
contract and group snapshot codec existed. Green: the full all-targets suite
passed with loopback access. The SQLite fixture verifies that a rejected
transition preserves the prior revision and available KeyPackage. It reopens
the database and checks the final grant, epoch and ciphertext after revocation.
The HTTP smoke test enrolls a device and publishes and lists its KeyPackage.
The legacy sync regression also passed after limiting the trusted revoker
requirement to devices already participating in MLS groups.
