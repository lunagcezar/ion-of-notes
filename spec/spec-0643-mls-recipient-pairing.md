# Spec 0643 — MLS-only pairing and workspace recovery ownership

## Purpose and evidence

MLS recipients deliberately start without a legacy workspace key. The
desktop verification function previously required that key before completing
every pairing. The workspace recovery envelope remains a singleton owned by
the workspace owner.

## Acceptance criteria and test scenarios

- Given a trusted MLS-only recipient and another device of their account,
  when both confirm the comparison code, then the new device becomes trusted
  without any legacy key envelope and can publish its own KeyPackage.
- Given a legacy device with a workspace key envelope, when it pairs
  another device, then the existing key delivery remains bound to the
  verified recipient and requires the workspace to be unlocked.
- Given a non-owner account, when it reads, replaces or deletes workspace
  recovery, then access is denied and the original envelope is unchanged.
- Given an authenticated remote recipient whose device cannot yet enroll,
  when enabling shared pages reports the failure, then device pairing still
  uses the authenticated member identity.

## Plan

Exercise code-confirmed pairing and the owner-only recovery API through
separate member credentials. Reuse the optional signed confirmation envelope.
There is no new listener or storage format.

## Verification

Red: MLS-only confirmation failed with the legacy unlock requirement, and
the non-owner request could read the recovery record. Green: the two
regressions pass. The HTTP desktop test opens sharing for the active recipient
and checks the signed pairing request after automatic enrollment is rejected
on their second profile. The legacy device identity suite also passes.

Final verification passed with `cargo fmt --all --check`, desktop and core
`cargo clippy --locked --all-targets -- -D warnings` (core adds
`--no-default-features`) and `cargo test --locked --all-targets --no-fail-fast`
with loopback access (971 passed across 91 targets).
