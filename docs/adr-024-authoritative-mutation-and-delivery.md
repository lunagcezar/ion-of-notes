# ADR-024 — Authoritative mutation and distributed delivery guarantees

## Status

Accepted for the eighth-review distributed consistency work. This decision
refines the revision and event commitments in
[ADR-023](adr-023-multi-node-consistency.md).

## Decision

The authoritative database transaction is the acceptance point for a document
mutation. It commits workspace and collaboration state together whenever both
change. The versions in those documents identify the accepted projection.
Clustered document mutations require an atomic snapshot adapter and synchronous
persistence. The distributed lease remains necessary to serialize writers.
Its published revision mirrors the durable workspace version for observation
and fencing. A mirror write cannot turn an already accepted mutation into a
failed request. The next lease holder checks the database against the mirror,
rejects a durable state behind the mirror, and repairs a lagging mirror from
the database.

Production coordination must prevent a writer holding an expired generation
from committing stale state. The authoritative transaction must validate the
previous version or a stored ownership generation when the lease model allows
takeovers. The in-memory integration lease stays exclusive until it is dropped.

The remaining contract will be implemented incrementally. Durable publication
records (spec 428) become part of the same transaction as accepted changes.
Delivery happens afterward with stable event identities so that retries and
process restarts can reconcile publication safely. Ephemeral presence and
awareness remain realtime messages. Mutation identity and a retrievable result
(spec 429) make database commit outcomes and interrupted responses resolvable.
Each durable identity is scoped to its workspace and authenticated principal.

## Boundaries

This decision covers document writes through clustered REST and WebSocket
operations. Session and account records remain governed by the authentication
store's own transaction rules. Production multi-node readiness still depends
on the production adapters and independent-process verification.
