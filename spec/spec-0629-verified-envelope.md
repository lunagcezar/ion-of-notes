# Spec 629 — Deliver an opaque device envelope with a signed final verification

## Scope and evidence

Review R18-11, R18-17 identified a gap in the shipped flow. Deliver an opaque device envelope with a signed final verification.

## Acceptance and regression scenarios

Given two separate profiles, when the target has acknowledged and an unlocked trusted initiator confirms, then the target can unlock with its own identity. A pending device has no access. Older confirmation clients retain their existing wire format.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_identity --test ui e2ee. The batch gate is cargo test --locked --all-targets.

Red: The verified target had no envelope and could not unlock.
Green: targeted gate passed. Both profile round trip and complete UI and identity crates passed. Independent review remains outstanding.
