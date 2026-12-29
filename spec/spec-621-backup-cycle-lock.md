# Spec 621 — Release the Restic job lock before sleeping between backup cycles

## Scope and evidence

Review R18-05 identified a gap in the shipped flow. Release the Restic job lock before sleeping between backup cycles.

## Acceptance and regression scenarios

Given a loop job, when its wait command begins, then a maintenance process can acquire the same lock. During backup the second writer must still fail.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test backup_restic. The batch gate is cargo test --locked --all-targets.

Red: The wait probe exited 42 while the lock was busy.
Green: targeted gate passed. The shipped loop now permits the probe and still rejects concurrent work.
