# Spec 626 — Initialize disposable Restic repositories and prepare container lock volumes

## Scope and evidence

Review R18-12, R18-13 identified a gap in the shipped flow. Initialize disposable Restic repositories and prepare container lock volumes.

## Acceptance and regression scenarios

Given clean volumes and a new test repository, when running backup and restore, then both container users can write a common lock and the restored SQLite revision matches the source.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --locked --test backup_restic. The batch gate is cargo test --locked --all-targets.

Red: Missing repository configuration and lock ownership checks failed.
Green: targeted gate passed. Real local Restic backup and CLI restore passed. Docker check uses bash scripts/bash/smoke-images.sh separately.
