# Spec 475 - Durable PostgreSQL workspace write fencing

## Purpose and scope
All clustered document writes carry the active lease token and expected workspace/collaboration revisions inside the accepting transaction.

## Acceptance criteria
- The final commit check validates the exact lease token, database expiry and ownership before any documents, CRDT state, outcome or publication becomes durable.
- Expired, released or reacquired leases cannot persist stale workspace, collaboration, CRDT or mutation records.
- PostgreSQL integration `postgres_expired_writer_cannot_persist_documents_crdt_or_collab` and `postgres_concurrent_mutations_reject_expired_writer_and_keep_acknowledged_pages` prove rejected writes leave no durable effect.

## Test scenarios
- `ClusterWriteContext`, `ClusterDocumentStore` fenced methods, server lease context lifecycle and PostgreSQL dual validation are implemented.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
