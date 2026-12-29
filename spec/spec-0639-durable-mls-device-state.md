# Spec 0639 — Durable MLS device state

## Purpose and evidence

ADR-029 requires MLS membership to survive restart. Spec 0608 keeps groups
and KeyPackage private material in an in-memory OpenMLS provider. Use the
existing credential store for a device-bound checkpoint and validate each
public KeyPackage against the enrolled device before publishing or consuming it.

## Acceptance criteria and test scenarios

- Given a device with an outstanding KeyPackage, when its checkpoint is
  reopened on the same device, then the recipient can process the matching
  Welcome and obtain the current page key.
- Given an existing group, when it restarts between membership changes, then
  it can process rotation and decrypt current group messages. A different
  device cannot open its checkpoint.
- Given a KeyPackage signed by another key or naming a different device,
  when validated against the enrolled recipient, then validation fails.

## Plan

Test restart through the credential port and OpenMLS membership through the
public model API. Keep private material in a versioned HPKE envelope addressed
to the current device. Rehydrate groups through OpenMLS storage loading.
The restart regression exercises the credential port and a private file
reopen, so the change needs no separate service startup smoke test.

## Verification

Red: the restart and device validation tests could not import a checkpoint
port or KeyPackage validation function. Green: all four targeted OpenMLS
tests passed, including private-file reopen and post-restart removal.

The all-targets suite passed with loopback access (963 tests).
Formatting and desktop/core Clippy gates passed.
