# Spec 0710: Storage architecture and crate extraction decision

## Purpose and scope

Record the R21 storage architecture re-evaluation: keep SQLite, PostgreSQL and
Redis adapters in the root crate behind existing ports, keep coordination DTOs
in `ion-server`, and defer `ion-storage` extraction until transactional
mutation, revision, retention and conformance contracts are stable.

## Evidence used

- R21 findings R21-01/R21-04/R21-08 and specs 0697/0700/0702/0706.
- ADR-031 storage ports evaluation and its spec 0692 amendment.

## Acceptance criteria

- **Given** the R21 integrity fixes, **then** ADR-031 records the dated
  re-evaluation, the criteria required before `ion-storage`, and the decision
  not to create the crate now.
- **Given** the refactoring roadmap, **then** the store-ports row links the
  R21 changes and deferred extraction criteria.

## Test scenarios

- Documentation consistency gate (`cargo test --test docs`).

## Plan and task list

1. Amend ADR-031 with R21 transactional/idempotency findings and extraction
   preconditions.
2. Update the refactoring roadmap and documentation index/ledger.
3. Run docs checks and commit.

## Verification

- `cargo test --test docs` passed after the ADR/roadmap update.
