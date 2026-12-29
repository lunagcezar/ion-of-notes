# Spec 636 — Record the E2EE release boundary and require independent deployment evidence

## Scope and evidence

Review R18-17 identified a gap in the shipped flow. Record the E2EE release boundary and require independent deployment evidence.

## Acceptance and regression scenarios

Given local checks alone, when reviewing readiness, then all 17 findings have traceable dispositions and the production gate remains blocked pending independent review and rollout evidence. The scope is the evidence record. No external approval is implied.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_security. The batch gate is cargo test --locked --all-targets.

Red: The security suite failed because the threat model lacked a traceable R18 evidence record.
Green: targeted gate passed. Formatting, both Clippy profiles and cargo test --locked --all-targets --no-fail-fast passed with 959 tests across 91 targets. Independent review and production rollout remain outstanding. See the [R18 release evidence](../docs/review-response.md#r18-verification-and-release-decision).
