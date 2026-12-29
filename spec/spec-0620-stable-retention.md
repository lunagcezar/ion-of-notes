# Spec 620 — Group temporary Restic paths by stable host and tag for retention

## Scope and evidence

Review R18-04 identified a gap in the shipped flow. Group temporary Restic paths by stable host and tag for retention.

## Acceptance and regression scenarios

Given three snapshots of one installation from unique paths, when applying maintenance in dry run, then at least one expires while another installation remains separate.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test backup_restic. The batch gate is cargo test --locked --all-targets.

Red: Maintenance omitted stable grouping.
Green: targeted gate passed. bash scripts/bash/smoke-retention.sh selected one removal and retained the other host with real Restic.
