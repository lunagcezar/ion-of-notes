# Spec 479 - Transactionally idempotent cluster initialization

## Purpose and scope
Missing workspace/collaboration documents are initialized under one database advisory lock inside one transaction; concurrent starters converge on one identity and state.

## Acceptance criteria
- `initialize_or_load_snapshot` fills only missing documents and returns the winner to every starter.
- Concurrent fresh-database startup cannot create competing workspace identities or mismatched collaboration state.
- `postgres_concurrent_initialization_converges_on_one_snapshot` runs four barrier-synchronized starters with distinct candidates and verifies one coherent stored pair.

## Test scenarios
- Startup composition uses `initialize_or_load_snapshot`; account seeding uses the returned common owner.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
