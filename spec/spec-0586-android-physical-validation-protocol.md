# Spec 586 — Android physical tablet validation protocol

## Scope and evidence

The audit identified physical Android testing as a P1 item. This environment
has no physical tablet, so actual device execution cannot be honestly claimed.
This spec turns the pending release gate into a concrete, evidence-producing
protocol covering every known blocker and keeps the status deferred until the
evidence exists.

## Acceptance and tests

- Given a release owner with a physical tablet, when they follow the protocol,
  then they can build/install the APK, collect device/logcat/screenshot evidence
  and run checks for local persistence, HTTPS login, IPA/constructed-script
  input, IME preedit, rotation, 44 logical-pixel touch targets, TalkBack
  accessibility, background/force-stop unacknowledged edit recovery, offline
  reconnect/conflict, history restore and complete backup/restore.
- Given a run, then a pass/fail summary table records evidence for every check
  and the release gate remains Deferred until all rows pass.
- Given the readiness matrix and build guide, then they link the protocol and
  keep physical validation explicitly Deferred, without claiming emulator
  evidence as device proof.

## Plan

Add `docs/operations/android-physical-validation.md`, link it from the readiness matrix
and build guide, add a drift test asserting the protocol covers all release
blockers, and record the requirement.
