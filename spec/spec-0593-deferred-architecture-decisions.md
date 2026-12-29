# Spec 593 — Explicit deferral of large P2 architecture changes

## Scope and evidence

The audit's remaining P2 candidates (desktop SQLite default, Cargo workspace
split, end-to-end encryption) are architectural changes with migration and
product-risk costs. The plan sequenced them after real dogfooding evidence;
this spec records explicit decisions, revisit criteria and non-claims.

## Acceptance and tests

- Given the ADR, then each of the three items states the decision, why it is
  deferred, the evidence required to revisit it and the compatibility/rollback
  constraints.
- Given documentation, then the ADR is linked from the index and requirements,
  the ADR range is current, and a drift test guards the decision text.
- Given E2EE, then the decision explicitly says no E2EE is claimed until a
  threat-model and key-management design exists.

## Plan

Add `docs/adr/adr-028-deferred-large-architecture-changes.md`, link it from the
index and requirements, guard it in `tests/extension_model.rs`, and record the
changelog entry.
