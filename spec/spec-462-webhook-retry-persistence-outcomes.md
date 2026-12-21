# Spec 462 — Report webhook retry persistence outcomes

## Purpose and scope

Resolve the twelfth-review finding R12-03. Manual `POST /api/v2/webhook_deliveries/retry`
must not return HTTP 200 after its persistence attempt fails or its commit
acknowledgment is uncertain. The local retry operation now separates retry
planning from durable acceptance, returns a typed `WebhookRetryOutcome`, and
reconciles an uncertain acknowledgment against durable collaboration state.
Background delivery preparation keeps its existing outbox durability guard.
External production PostgreSQL/Redis rehearsal remains pending.

## Evidence

- `src/server/services/webhooks.rs` discarded the boolean from `persist_outbox`
  inside `retry_webhook_deliveries_local`; the route then returned 200 with the
  modified in-memory deliveries.
- The twelfth review reproduced HTTP 200 with a changed `next_attempt_at` while
  the simulated atomic snapshot failure left the stored delivery unchanged.

## Acceptance criteria

- Given the durable retry update commits, `POST /api/v2/webhook_deliveries/retry`
  returns 200 and both the response and stored delivery carry the new schedule.
- Given persistence fails before commit, the endpoint returns an explicit 503
  service-unavailable response and the stored and in-memory schedules remain
  unchanged.
- Given the commit is accepted but its acknowledgment is lost, the server
  reconciles against durable collaboration state and reports the committed
  retry exactly once.
- Given a later request reads deliveries after failure, it observes the
  authoritative stored schedule.
- Given a node restarts after an accepted retry, the accepted schedule is
  preserved.

## Test scenarios (written before implementation)

1. `tests/cluster.rs` `clustered_http_webhook_retry_reports_persistence_failure_and_reconciles`:
   simulated snapshot failure returns 503, unchanged stored/in-memory schedule,
   subsequent GET reconciliation, successful retry, fresh-node restart read.
2. `tests/cluster.rs` `clustered_http_webhook_retry_reconciles_uncertain_commit_acknowledgment`:
   simulated lost acknowledgment after commit returns the confirmed 200 outcome,
   reconciles in-memory state and the following GET.
3. Existing `clustered_http_webhook_retry_updates_pending_deliveries` and
   `tests/webhooks.rs` delivery/retry tests remain green.

## Design

- `WebhookRetryOutcome` (`Confirmed`, `Unchanged`, `PersistenceFailed`,
  `Unconfirmed`) is the typed result of scheduling pending deliveries.
- The local retry path builds a candidate collaboration state, commits it with
  `commit_collab_candidate` and only adopts it after durable acceptance.
- On error, `reconcile_collab_from_store` reloads durable collaboration state.
  Matching the candidate confirms a lost acknowledgment; stored-but-different
  state confirms failure and restores in-memory state; unreadable state marks
  the outbox non-durable and returns `Unconfirmed`.
- The HTTP route maps confirmed/unchanged outcomes to 200 and failed/unconfirmed
  outcomes to 503 with retry guidance.
- Existing background flush/prepare/send paths retain the durable outbox guard.

## Plan / tasks

- [x] Add failing clustered persistence-failure and uncertain-acknowledgment
  regressions and observe red.
- [x] Add typed retry outcome, candidate commit and durable reconciliation.
- [x] Return explicit failure status from the HTTP endpoint.
- [x] Update review ledger, spec index, changelog and multi-node guide.
- [x] Run cluster/webhook tests and quality gates.
