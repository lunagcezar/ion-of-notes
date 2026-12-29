# Spec 470 — Independent multi-node operational verification plan

## Purpose and scope

Define the independent multi-node runtime and operational verification plan
requested by the twelfth review (proposal 479). The current checkout verifies
the coordination contract with in-process shared adapters but does not wire
production external coordination adapters or run a multi-container rehearsal.
This spec records preconditions, missing adapter work, an executable scenario
matrix, evidence requirements and gate discipline without claiming runtime or
operational verification.

## Evidence

- `docs/operations/multi-node.md` readiness table keeps Runtime verified and Operationally
  verified Pending.
- `src/cluster/*` contains in-memory integration adapters plus
  `InMemoryRevisionCoordinator`, `InMemoryEventBus`, `InMemoryWorkerCoordinator`
  and in-memory content fixtures; `app::serve` does not compose them for
  multi-node CLI deployment.
- Docker and Android tooling exist on the host, but no independent multi-node
  deployment was run in this session.

## Acceptance criteria

- Given the multi-node guide, then it lists concrete missing adapter work
  required before multi-node CLI startup can use shared coordination.
- Given an independent environment, then the plan defines scenarios for
  startup validation, cross-node auth, writes, authoritative CRDT replay,
  reset/restart recovery, worker ownership, bounded media, backup/restore,
  failure injection and rolling upgrade with required evidence.
- Given readiness reporting, then Runtime verified and Operationally verified
  remain Pending until independent artifacts exist; in-memory harness success
  is explicitly not accepted as a substitute.
- Given documentation checks, then the guide retains the readiness strings and
  honest pending gates.

## Test scenarios

1. `tests/docs.rs` `multi_node_operations_guide_covers_prerequisites_and_recovery`
   continues to assert required guide content and pending readiness rows.
2. Manual documentation review confirms scenarios reference actual ports and
   files (`RevisionCoordinator`, `WorkerCoordinator`, `ClusterEventBus`,
   `ContentStore`, `cluster_crdt_documents`, `content_store` range behavior).

## Documentation changes

- Added section 7 to `docs/operations/multi-node.md` with preconditions, scenario matrix,
  evidence requirements and gate discipline.
- Updated the twelfth-review ledger with follow-up test/planning references.

## Plan / tasks

- [x] Document missing production adapter prerequisites honestly.
- [x] Define the independent environment scenario matrix and evidence rules.
- [x] Keep readiness gates Pending and reference the plan from ledgers.
- [x] Run docs and quality gates.
