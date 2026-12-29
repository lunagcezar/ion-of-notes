# ADR-023 — Multi-node consistency and operational ownership

- **Status:** Accepted for opt-in multi-node foundations (specs 401-408)
- **Date:** 2026-12-19
- **Related:** sixth comprehensive review, specs 401-408, `docs/operations/deployment.md`

## Context

The application now supports SQLite, optional PostgreSQL persistence, optional
Redis rate limits, WebSocket realtime, collaboration history and background
webhook delivery. Those adapters do not by themselves define how multiple
application instances agree on accepted workspace revisions, distributed
events, uploaded content or background job ownership. The current workspace
mutex and realtime hub are process-local.

Without an explicit decision, running two servers against a shared database
would allow stale in-memory workspace projections, duplicated webhook work,
local-only media and sessions whose revocation is not seen by other nodes.

## Decisions

1. **Authoritative state:** PostgreSQL is the authoritative durable store for
   multi-node operation. Each node keeps an immutable read projection but must
   reload shared workspace/collaboration state before handling a request under
   a distributed workspace lease. The workspace version is the monotonic
   revision recorded through a `RevisionCoordinator`; stale commits fail.
2. **Write coordination:** Start with a single-writer lease per workspace
   (`RevisionCoordinator::acquire` / `commit`) rather than unrestricted
   independent node writes or a consensus protocol. The in-process mutex stays
   for single-node operation.
3. **Content storage:** Uploaded bytes are addressed workspace-scoped IDs
   through a `ContentStore` port. Local files serve single-node deployments;
   multi-node deployments require a shared implementation and participate in
   backup/restore.
4. **Realtime distribution:** Nodes exchange ordered, sequenced `ClusterEvent`s
   through a `ClusterEventBus` with bounded resume. A cursor older than the
   retained log requires a resync from authoritative state. Presence/awareness
   events and authorization/auth invalidation travel on the same bus; local
   WebSocket hubs receive remote events via a bridge.
5. **Worker ownership:** Background work (initially the webhook worker) claims
   expiring `JobLease`s carrying an ownership generation. A stale worker cannot
   renew or release a takeover lease; an expired lease allows another node to
   recover the job.
6. **Session and authorization consistency:** Sessions live in the shared auth
   store. Nodes cache resolved connections only while the shared auth epoch and
   collaboration state stay current; auth/access invalidation events clear
   caches, and every clustered request reloads shared state before dispatch.
7. **Operational modes:** Explicit modes are Local Desktop, Single Node
   Self-Hosted and Multi Node Self-Hosted. Configuration is validated against
   required backends; unsupported combinations fail closed. Multi-node mode
   requires PostgreSQL, shared content storage, shared realtime distribution,
   shared worker ownership and a non-empty unique `ION_OF_NOTES_NODE_ID`.

## Consequences

- Single-node behavior, existing desktop flows and the in-process mutex remain
  unchanged unless a `ClusterWiring` is explicitly attached to a server.
- Multi-node coordination is testable deterministically with shared in-memory
  adapters in a two-node harness; external PostgreSQL/Redis adapters and
  production deployment of multi-node mode remain opt-in operations that must
  reject unconfigured combinations.
- The CLI `--serve` refuses a multi-node deployment mode without explicit shared
  cluster wiring rather than silently running process-local coordination.
- Backup/restore verification and operational runbooks must include shared
  content storage when multi-node mode is enabled.
