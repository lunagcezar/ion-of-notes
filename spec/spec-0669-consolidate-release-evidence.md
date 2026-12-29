# Spec 0669 — Consolidate client distribution, docs and test evidence

## Purpose and evidence

The last R19 roadmap item consolidates the native-first web retirement,
documentation consistency and recovery/release evidence across specs 0644–0668.

## Scope

Add `docs/operations/client-distribution.md` defining platform roles, the
browser administrative boundary, distribution rules and the E2EE production
gate. Update README, architecture, requirements, E2EE, deployment, upload
security and study guide to remove stale browser-editor/push instructions and
point to the portal/native-client model. Add a docs regression test.

## Acceptance criteria

- Client distribution policy exists with platform roles, portal boundaries and
  native-first distribution rules.
- Current docs no longer instruct users to edit documents or enable browser push
  at `/app`; `/app` is documented only as an alias redirecting to `/admin`.
- E2EE feature matrix and recovery/production-gate evidence remain consistent
  with specs 0644–0668.
- All requested R19 specs are indexed as implemented and docs tests pass.

## Test scenarios

New docs test `client_distribution_and_portal_boundaries_are_documented`;
full docs/architecture tests and the final Rust gate.

## Verification

`cargo test --offline --test docs --test architecture` passed; final fmt,
clippy and full test suite recorded in the final batch summary.
