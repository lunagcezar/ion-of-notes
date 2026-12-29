# Spec 0664 — ADR for native-first clients and retiring the web editor

## Purpose and evidence

R19 recommended discontinuing the browser document editor while keeping a
minimal administrative portal because the server-served web client cannot
establish the same E2EE trust boundary as a native client and duplicates
editing work.

## Scope

Record the decision in ADR-032: native clients own editing/E2EE/content;
server web routes become a minimal administrative portal; dedicated account and
authentication routes replace `/app` query links; PWA/push/editor UI retire.
Also note that ADR-020's web-editor strategy is superseded for document
editing.

## Acceptance criteria

- ADR-032 defines the native-first client strategy, admin portal limits,
  dedicated routes and retirement scope.
- ADR-020 remains historical and links the superseding decision.
- Spec index, docs index/architecture, requirements, changelog and R19 ledger
  record the decision.

## Test scenarios

Documentation gate `tests/docs.rs` validates links, tables and spec index.

## Verification

`cargo test --offline --test docs` passed (17 tests).
