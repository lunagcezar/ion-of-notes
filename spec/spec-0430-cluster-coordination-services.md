# Spec 430 — Separate cluster coordination responsibilities

## Purpose and scope

Implement the eighth-review recommendation to separate cluster publication,
consumption and recovery from the server state facade. Retain the behavior
covered by specs 422–429.

## Acceptance criteria

- Given an ordered publication failure, when either delivery queue is drained,
  then its service preserves the existing retry and acknowledgment rules.
- Given an event page or history gap, when the server applies the effects,
  then the consumer owns the applied cursor and reset completion state.
- Given clustered REST and WebSocket operations, when they enter the server,
  then its cluster integration connects the shared ports to workspace,
  collaboration, CRDT and realtime effects.

## Test scenarios and plan

- [x] Guard the module ownership boundary in the architecture suite.
- [x] Extract ordered delivery, bounded consumption and reset recovery into
  cluster modules and move their application integration into `server/cluster`.
- [x] Run cluster regressions and the existing two-node HTTP/WebSocket smoke.
  No new listener wiring is introduced.

## Verification

- Red, `cargo test --locked --no-default-features --test architecture
  cluster_event_coordination_has_explicit_owners` found event coordination in
  the server facade.
- Green, `cargo test --locked --no-default-features --test cluster --test
  architecture` (44 tests) and `cargo test --locked --all-targets
  --no-default-features --no-fail-fast --quiet` (542 tests).
- Green, `cargo fmt --check`, `git diff --check` and
  `cargo clippy --lib --no-default-features -- -D warnings`.
