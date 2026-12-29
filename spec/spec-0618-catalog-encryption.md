# Spec 618 — Keep encrypted collaboration records separate across local catalog transitions

## Scope and evidence

Review R18-02 identified a gap in the shipped flow. Keep encrypted collaboration records separate across local catalog transitions.

## Acceptance and regression scenarios

Given two encrypted catalog entries, when switching A to B to A and reopening SQLite, then each recovery key and device directory belongs to its original entry.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_workspace. The batch gate is cargo test --locked --all-targets.

Red: The original recovery key failed after switching back.
Green: targeted gate passed. SQLite reopen and both recovery envelopes verified.
