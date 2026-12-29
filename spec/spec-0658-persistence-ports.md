# Spec 0658 — Consolidate persistence ports and evaluate `ion-storage`

## Purpose and evidence

R19-10 listed `ion-storage` as a medium-priority extraction and asked to
consolidate persistence ports. The current port traits were interleaved with
JSON adapters and file-path helpers in `src/store.rs`.

## Scope

Split persistence port traits and cluster snapshot DTOs into
`src/store/ports.rs`, re-export them from the store facade, and record the
`ion-storage` extraction evaluation in ADR-031. No adapter or wire behavior
changes.

## Acceptance criteria

- Given `src/store/ports.rs`, then it declares the persistence and cluster
  ports and contains no adapter, filesystem or UI dependency.
- Given `src/store.rs`, then all existing public port/DTO paths remain
  available through re-export and JSON/SQLite/PostgreSQL adapters keep
  compiling unchanged.
- Given ADR-031, then the decision to defer `ion-storage` until collaboration/
  server boundaries stabilize is explicit with revisit criteria.
- Architecture documentation and the module tree stay consistent.

## Test scenarios

Existing store/sqlite/postgres/architecture/docs tests plus the new module
tree check; architecture test asserts ports file exists and has no UI imports.

## Verification

`cargo test --offline --test architecture --test docs --test store --test store_port`
passed; core check compiles with the moved ports.
