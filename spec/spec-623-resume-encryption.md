# Spec 623 — Resume interrupted desktop setup from private credentials

## Scope and evidence

Review R18-08 identified a gap in the shipped flow. Resume interrupted desktop setup from private credentials.

## Acceptance and regression scenarios

Given a credential write failure after enrollment, when retrying from the same profile, then setup reuses the identity and recovery material, finishes once and does not add a second device.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_identity. The batch gate is cargo test --locked --all-targets.

Red: Retry tried to enroll a new device and failed with HTTP 400.
Green: targeted gate passed. Injected credential failure and cargo test --locked --test ui e2ee passed. No physical crash test.
