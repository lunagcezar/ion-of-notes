# Spec 483 - Incremental PostgreSQL page and block writes

## Purpose and scope
PostgreSQL document persistence upserts only pages and blocks whose stored position/content changed and deletes only missing rows.

## Acceptance criteria
- Explicit replacement still writes coherent final state without delete-all/reinsert-all churn.
- Unchanged page and block rows retain their timestamps across title-only and block-only edits.
- `postgres_incremental_persistence_only_updates_changed_rows` verifies changed vs unchanged `updated_at` values for pages and blocks.

## Test scenarios
- Incremental diff writer implemented; full write-amplification benchmark remains an operational performance follow-up.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
