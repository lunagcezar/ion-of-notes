# Spec 0652 — Full recovery and device-loss policy
> Historical note (spec 0691): spec 0670 later recorded the project production decision with the README disclaimer; the recovery policy remains current and independent audit/drills remain outstanding verification.

## Purpose and evidence

R19 warned that restoring a server backup does not by itself recover MLS
pages: shared pages depend on remaining device state. The review asked for an
explicit product policy and test matrix per incident.

## Scope

Define and document the recovery matrix for server loss, single-device loss,
last administering device loss/revocation, all-device loss, old backup
restore, long-offline devices and compromised-device revocation, linking each
outcome to implemented tests or the production gate.

## Acceptance criteria

- Given an operator or reviewer, then `docs/security/e2ee.md` states the
  required outcome and evidence for every incident above.
- The policy keeps emergency revocation available, preserves local drafts on
  conflicts, and does not claim server backup alone recovers MLS pages.
- Production readiness remains blocked on independent cryptographic review and
  operational recovery drills.

## Test scenarios

Documentation gate `tests/docs.rs` validates links and the E2EE threat-model
document; existing recovery, pairing, readmission, conflict and impact tests
cover the referenced behaviors.

## Verification

`cargo test --locked --test docs` passed (16 tests). Referenced integration
tests from specs 0628–0650 remain green.
