# Spec 592 — Extension model decision

## Scope and evidence

The audit's P2 list included plugins/extensibility, while the improvement plan
explicitly deferred speculative plugin work until dogfooding demonstrates a
real need. This spec records the supported extension boundary and the criteria
for any future plugin runtime so the decision is explicit rather than implied.

## Acceptance and tests

- Given the accepted ADR, then the stable extension surface is the versioned
  HTTP/WebSocket API, scoped integration tokens, signed webhooks, generated
  OpenAPI and official TypeScript/Python SDKs.
- Given a future plugin proposal, then it must run outside the authoritative
  server memory boundary or in a capability-scoped host with timeouts/resource
  budgets, use scoped tokens/events, version manifests/events, preserve the
  existing compatibility contract, and define installation/revocation/upgrade/
  offline behavior.
- Given the documentation index, then ADR-027 is linked and the ADR range is
  current; the drift test guards the decision text.

## Plan

Add `docs/adr/adr-027-extension-model.md`, link it from the documentation index
and requirements, add `tests/extension_model.rs`, and record the changelog.
