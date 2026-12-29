# Spec 0670 — Declare E2EE production support and add README disclaimer

## Purpose and evidence

The product owner decided that E2EE is allowed in production and requested an
explicit disclaimer in the README. Earlier docs still described production
E2EE as blocked and made no production claim.

## Scope

Record the production decision in README, DISCLAIMER, E2EE security guide,
client distribution policy, requirements and review ledger. Add a prominent
README **E2EE production disclaimer** stating that E2EE is production-supported
by project decision, has not received an independent third-party cryptographic
audit, provides no absolute security guarantee, and requires recovery-key,
trusted-device and offline-backup discipline. Retain the historical R18/R19
evidence records and update the current status matrix.

## Acceptance criteria

- README contains the E2EE production disclaimer with the independent audit and
  recovery-key warnings.
- `docs/security/e2ee.md` status matrix records E2EE as supported by project
  decision with disclaimer, not blocked.
- DISCLAIMER and client-distribution policy agree with the decision and keep
  no-warranty/residual-risk language.
- Docs regression tests enforce the disclaimer and current matrix.

## Test scenarios

Updated `tests/docs.rs::e2ee_status_matrix_is_current_and_non_contradictory`
and `tests/e2ee_security.rs::e2ee_release_gate_and_residual_risks_are_documented`.

## Verification

`cargo test --offline --test docs --test e2ee_security` passed.
