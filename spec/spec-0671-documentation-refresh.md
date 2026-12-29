# Spec 0671 — Refresh project documentation and technical study guide

## Purpose and evidence

The user requested documentation updated for all recent improvements,
specifically including `docs/technical-study-guide.md` with the E2EE
implementation and new architecture.

## Scope

Update README, architecture, API contract, deployment notes and the technical
study guide for specs 0644–0670: E2EE workspace snapshots, OpenMLS groups,
HPKE/device trust, delivery/replay/isolation, bounded history and stale-device
recovery, encrypted editor draft/conflict/incremental sync behavior,
revocation/recovery policy, production disclaimer, crate boundaries
(`ion-contract`, `ion-e2ee`, `ion-client`, `ion-server`, `ion-model`),
native-first administrative portal/legacy retirement and the E2EE benchmark.
Add study guide sections 24–25 (problem/mechanism/where to read/limits/
exercises) and update stale paths (page snapshots now in `ion-model`).

## Acceptance criteria

- README no longer advertises browser push/VAPID or web page editing; E2EE
  disclaimer and capabilities are current.
- `docs/architecture.md` documents the five workspace crates and facade paths.
- `docs/api-contract.md` reflects the portal/catalog and retired legacy flows.
- Technical study guide covers current E2EE and crate/native-portal sections
  with links to tests/specs and exercises.
- Documentation regression test enforces recent content and stale-phrase
  absence.

## Test scenarios

New `tests/docs.rs::recent_e2ee_crate_and_native_portal_docs_are_consolidated`;
existing docs query/link/table/Mermaid/module-index tests.

## Verification

`cargo test --offline --test docs` passed (19 tests).
