# Spec 634 — Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery

## Scope and evidence

Review R18-17 identified a gap in the shipped flow. Exercise desktop encrypted writes through SQLite, backup CLI and clean profile recovery.

## Acceptance and regression scenarios

Given a new catalog entry, when the desktop client saves and edits a page and uploads an encrypted attachment, then a separate profile can recover exact data from the CLI bundle. Scan for plaintext and reject conventional editor writes.

## Plan

1. Exercise the reported behavior through the affected interface.
2. Enforce the contract at the owning boundary and update the operator or client documentation.
3. Run the regression and record any external smoke limitations.

## Verification

Targeted gate: cargo test --locked --test e2ee_security. The batch gate is cargo test --locked --all-targets.

Red: The typed client lacked attachment retrieval and storage.
Green: targeted gate passed. The shipped CLI restored exact edited page and file bytes into a fresh profile.
