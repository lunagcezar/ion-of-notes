# Spec 622 — Detach revoked device identity during explicit recovery

## Scope and evidence

Review R18-06 identified a gap in the shipped flow. Detach revoked device identity during explicit recovery.

## Acceptance and regression scenarios

Given a revoked local device, when the user supplies a valid recovery key, then the desktop remains unlocked after refresh and the revoked identity stays inactive.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test ui revoked_recovery_view. The batch gate is cargo test --locked --all-targets.

Red: The recovery form remained locked after refresh.
Green: targeted gate passed. Headless desktop and cargo test --locked --test e2ee_identity passed.
