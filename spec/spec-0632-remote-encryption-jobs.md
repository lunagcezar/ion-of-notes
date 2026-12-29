# Spec 632 — Run remote encryption operations off the frame thread and bind results to the active session

## Scope and evidence

Review R18-16 identified a gap in the shipped flow. Run remote encryption operations off the frame thread and bind results to the active session.

## Acceptance and regression scenarios

Given an HTTP device directory held at a barrier, when the desktop opens Encryption, then the frame returns before the server releases its response. Discard abandoned session results and suppress overlapping refreshes.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test remote encrypted_directory. The batch gate is cargo test --locked --all-targets.

Red: The frame did not return before the held device request was released.
Green: targeted gate passed. Loopback test passed with sockets enabled. Six desktop E2EE tests also passed. An abandoned request can finish on the server.
