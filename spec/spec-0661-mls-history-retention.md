# Spec 0661 — Retain and recover bounded MLS history

## Purpose and evidence

R19-09 found unbounded per-page MLS transition history and an O(history)
scan for consumed KeyPackage references during package publication. Stale
devices could not be distinguished from current ones or explicitly recovered.

## Scope

- Bound retained transitions per page group (64) and advance `history_floor`
  when older commits are pruned.
- Index consumed KeyPackage references in `CollabState` across pruned history
  while keeping compatibility with existing transition scanning.
- Detect stale offline devices during delivery and report explicit
  `RecoveryRequired` issues instead of a silent discontinuous failure.
- Add `SharingSession::recover_device`, removing an old leaf and adding the
  device's fresh KeyPackage in one atomic Advance so its Welcome replaces the
  stale local group state.

## Acceptance criteria

- Given more than 64 rotations, then each MLS group retains at most 64
  transitions and records a history floor covering dropped commits.
- Given a device whose local epoch is below the floor and with no retained
  Welcome, then refresh reports `RecoveryRequired` and other pages remain
  unaffected; the device may publish a fresh KeyPackage.
- Given a full-access admin and that fresh package, then explicit device
  recovery removes the old leaf and adds the new one atomically; the stale
  device catches up via the new Welcome and saves a new revision.
- Consumed KeyPackage references remain rejected after history pruning.

## Test scenarios

New integration test
`mls_history_retention_marks_stale_device_for_recovery_and_readmits_it`
performs 66 rotations, verifies retained length/floor, stale `RecoveryRequired`,
fresh KeyPackage publication, atomic recovery, catch-up and save. Existing
sharing tests cover delivery and consumed-package rejection.

## Verification

Red: stale device refresh failed and history grew unbounded; recovery hit a
decryption/order error. Green: the retention test passes in ~6 s; sharing
suite passes.
