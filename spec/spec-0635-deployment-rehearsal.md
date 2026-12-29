# Spec 635 — Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources

## Scope and evidence

Review R18-03, R18-12, R18-13, R18-14 identified a gap in the shipped flow. Exercise deployment images, SFTP transport and PostgreSQL restore with disposable resources.

## Acceptance and regression scenarios

Given two non-root image targets, an isolated SFTP subsystem and a fresh PostgreSQL container, when rehearsing backup and recovery, then verify HTTP readiness, shared lock access, media and a database row.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test deployment --test docs. The batch gate is cargo test --locked --all-targets.

Red: The real-service rehearsal was missing and server startup required a password.
Green: targeted gate passed. bash scripts/bash/smoke-recovery.sh passed with local SFTP subsystem and PostgreSQL 16. ION_SMOKE_IMAGE=ion-smoke-63550 bash scripts/bash/smoke-images.sh passed using both images built in this session. No remote SSH host tested.
