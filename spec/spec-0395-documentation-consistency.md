# Spec 395 — Specification and architecture documentation consistency

## Purpose and evidence

Resolve sixth-review findings R6-11 and R6-12. The specification index still
described specs 347-379 as a pending implementation plan and spec-377 as
partially pending, the Android evaluation row still said plan, `AGENTS.md`
described the removed legacy HTTP parser, and the repository lacked a single
readiness vocabulary that distinguished build, integration, runtime and
operational verification.

## Acceptance criteria

- `spec/README.md` indexes every `spec/spec-*.md` file with a documented status
  and contains no stale contradictory plan rows or removed-component notes.
- `spec/README.md` defines the shared readiness vocabulary: Designed,
  Implemented, Build verified, Integration verified, Runtime verified,
  Operationally verified and Deferred.
- `AGENTS.md` describes `src/server/http.rs` as the loopback listener handoff
  to Axum and does not mention the removed parser or `serve_once`.
- `docs/operations/android-build.md` and `docs/operations/deployment.md` state their current
  readiness level using that vocabulary rather than implying runtime or
  operational verification from a build.
- `docs/index.md` names the latest specification range, and the docs test
  enforces spec index coverage, valid statuses, stale-text rejection, readiness
  vocabulary and range currency.

## Test scenarios (written before implementation)

- `tests/docs.rs` — `specification_status_and_readiness_documents_are_consistent`.
- Existing `tests/docs.rs` link, table and Mermaid checks.

## Design

Keep documentation ownership as established: `spec/README.md` is the canonical
spec index, `AGENTS.md` holds conventions, `docs/index.md` summarizes current
status, and deployment/Android pages record readiness. The docs integration
test reads these files and fails on drift.

## Plan / tasks

- [x] Reconcile the spec index, AGENTS architecture tree and current docs range.
- [x] Add the readiness vocabulary and apply it to Android and deployment docs.
- [x] Add the documentation consistency regression test.
- [x] Update the review ledger, changelog and commit.

## Verification

- Green, `cargo test --locked --test docs` — both documentation gates pass.
- The new gate found and corrected missing index rows for specs 287 and
  291-322 in addition to the stale plan and component text named by the review.
