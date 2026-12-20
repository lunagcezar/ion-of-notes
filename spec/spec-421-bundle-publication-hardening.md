# Spec 421 — Hardened workspace bundle publication and authenticity boundary

## Purpose and evidence

Resolve R7-13. Bundle publication has no completion marker despite comment,
no directory sync, no Windows private ACL, and manifest authentication is
undocumented; crash between renames leaves a partial destination.

## Acceptance criteria

- Workspace bundle writes a real completion marker after entries/files are synced; restore validates marker and rejects/interprets incomplete publication clearly; recovery/cleanup of interrupted destination documented and tested.
- Staged bundle/restore roots and files apply private permissions on Unix and owner-only DACL on Windows using shared ACL helper.
- Manifest authenticity boundary explicitly documented as integrity-only (accidental corruption, not attacker authentication); optional signing/MAC explicitly out of scope.
- Tests cover missing marker rejection, interrupted/partial publication cleanup or recovery, sync ordering, Windows ACL/Unix modes where platform supports, and existing backup/restore round-trip integrity.

## Test scenarios (written before implementation)

- `tests/release.rs` — marker validation, interrupted publication, permissions.
- `tests/deployment.rs`/docs — authenticity documentation check.

## Design

Write `COMMITTED`/completion marker last after fsync files/directories; publish directory with completion marker; validate on restore; apply existing `write_private_file`/Windows ACL logic to staging root/files; document threat model.

## Plan

- [ ] Add completion marker, fsync and validation.
- [ ] Apply platform-private permissions to bundle/restore roots.
- [ ] Add interrupted publication/permission tests and docs.
