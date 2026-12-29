# Spec 625 — Reconcile local verification codes when challenges are replaced or retired

## Scope and evidence

Review R18-10 identified a gap in the shipped flow. Reconcile local verification codes when challenges are replaced or retired.

## Acceptance and regression scenarios

Given a pending code, when its pair starts a replacement, then only the new code remains and the pending UI still works. Remove retired codes on subsequent successful refresh.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test ui e2ee_. The batch gate is cargo test --locked --all-targets.

Red: The replaced code was still in the credential store.
Green: targeted gate passed. Headless replacement followed by acknowledgement and confirmation passed. Unindexed orphan codes from older installations cannot be enumerated.
