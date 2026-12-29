# Spec 619 — Build the server runtime by default and pin container targets

## Scope and evidence

Review R18-03 identified a gap in the shipped flow. Build the server runtime by default and pin container targets.

## Acceptance and regression scenarios

Given a default or named server build, when inspecting the resulting image, then the entrypoint serves HTTP. Verify both health endpoints and the separate backup image with Docker.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test deployment. The batch gate is cargo test --locked --all-targets.

Red: Default build ended at backup.
Green: targeted gate passed. Docker smoke started separately with bash scripts/bash/smoke-images.sh. Requires Docker and registry access.
