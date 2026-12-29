# Spec 628 — Pair a new desktop through a signed public request before code confirmation

## Scope and evidence

Review R18-11, R18-17 identified a gap in the shipped flow. Pair a new desktop through a signed public request before code confirmation.

## Acceptance and regression scenarios

Given separate local stores, when the new desktop sends its public pairing request and a trusted device approves it, then the directory contains a pending device without a content envelope. No secret crosses the clipboard.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_identity --test ui e2ee. The batch gate is cargo test --locked --all-targets.

Red: The public pairing entry points did not exist.
Green: targeted gate passed. Separate credential stores plus headless UI tests passed. The transfer uses signed public JSON rather than a QR camera.
