# Spec 481 - Durable publication identities beyond event retention

## Purpose and scope
Schema v8 stores publication identity to sequence mappings in `cluster_event_publications`, independent of retained event rows.

## Acceptance criteria
- Retrying a durable publication after its event row was evicted returns the original sequence and does not emit a new event.
- Publication deduplication survives event-log retention expiry.
- Adapter test republishes `publication-1` after eviction, gets original sequence 2 and unchanged latest sequence 5.

## Test scenarios
- Migration v8, PostgreSQL event publishing and in-memory publication map implemented; rolling rehearsal script asserts schema 8.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
