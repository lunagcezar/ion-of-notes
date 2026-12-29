# Spec 624 — Migrate only eligible legacy first-device records on snapshot load

## Scope and evidence

Review R18-09 identified a gap in the shipped flow. Migrate only eligible legacy first-device records on snapshot load.

## Acceptance and regression scenarios

Given a pre-616 directory, when reloading, then only the original active self-enrolled device with validated enrollment and envelope inherits first-device status. Explicit pending, approved secondary and revoked records remain untrusted.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_identity. The batch gate is cargo test --locked --all-targets.

Red: The legacy first record remained pending.
Green: targeted gate passed. Serialized pre-616 directory regression includes secondary, revoked, explicit-null and invalid records.
