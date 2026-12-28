# ADR-027 — Extension model: API, webhooks and SDKs before plugins

- Status: Accepted (2026-12-28)
- Context: audit recommendations for an integration ecosystem and plugin
  extensibility, and the dogfooding-first roadmap.

## Decision

The supported extension boundary is the versioned HTTP/WebSocket API,
scoped integration tokens, signed outbound webhooks, the generated OpenAPI
contract and the official TypeScript/Python SDKs. A plugin runtime (in-process
or sandboxed) is **not** introduced before dogfooding demonstrates concrete
extension needs that the API/webhook boundary cannot satisfy.

When that need arises, a future plugin design must:

- run outside the authoritative server's memory safety boundary or in a
  capability-scoped host with explicit timeouts and resource budgets;
- use scoped tokens/events rather than ambient session privileges;
- version its manifest and events and preserve the existing OpenAPI/webhook
  compatibility contract;
- define installation, revocation, upgrade and offline behavior before code.

## Consequences

- Integrators can build n8n workflows, scripts and language clients today
  without installing code into the server process.
- No compatibility promise is made for unshipped plugin APIs.
- The existing webhook event catalogue and integration token scopes are the
  stable extension surface; extend them additively.
