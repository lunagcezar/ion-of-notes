# Spec 631 — Refresh visible device state and count only trusted devices for this member

## Scope and evidence

Review R18-11, R18-15 identified a gap in the shipped flow. Refresh visible device state and count only trusted devices for this member.

## Acceptance and regression scenarios

Given an open encryption view, when a peer updates a challenge, then poll while visible. Given a pending and a trusted device, when opening Share, then count only the trusted one.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test ui e2ee. The batch gate is cargo test --locked --all-targets.

Red: Share did not count the one trusted device.
Green: targeted gate passed. Headless sharing and pending verification passed. Simultaneous remote interaction is tracked with the remote worker.
