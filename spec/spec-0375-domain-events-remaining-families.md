# Spec 375 - Route remaining mutation families through DomainEvent

Complete the webhook event architecture: identify every remaining direct
`emit_webhook` call for block, database, view, share and file families and
route it through the `DomainEvent`/`notify` path, one family at a time, keeping
existing event names, payloads, ordering and delivery behavior.

## Purpose and scope

- Inventory direct webhook emissions versus `DomainEvent` coverage (page,
  comment, view/file paths as documented) and define/append the missing event
  variants for the families that still bypass the central path (block, database,
  share and any residual call sites).
- Emit events from the mutation use cases with the correct workspace/page/
  actor/payload after a successful durable write; ensure failed/rejected
  mutations do not emit; keep persistence, change-feed and write calls
  explicit where they belong.
- One resource family per commit/slice; preserve documented webhook event names,
  aggregation, signatures, retry/outbox behavior and tests.
- Update `docs/engineering/refactoring-roadmap.md` (and webhook event docs) when complete.
- Out of scope: new webhook event types or subscription filters, changing
  delivery/retry semantics, collapsing `write` into `DomainEvent` if it
  complicates ordering (document why if deferred).

## Evidence

- `docs/engineering/refactoring-roadmap.md` §2 defers: "Extend `DomainEvent` to the
  remaining families, then fold `write` into the event... block/database/share
  events still call `emit_webhook` directly."
- `src/server/events.rs` defines `DomainEvent`/`notify`; `src/server/**`
  contains mutation handlers/use cases and `src/webhooks.rs` defines event
  types.
- `tests/webhooks.rs` and `tests/persistence.rs` verify events/outbox/durable
  delivery; existing page/comment/view/file event coverage is documented.

## Acceptance criteria

- Given any mutation in the remaining families (block create/update/delete,
  database mutation, share change, etc.), when it succeeds, then it emits the
  same documented event through `DomainEvent`/`notify` as direct emission did,
  with identical fields and recipient/workspace scope; existing webhook tests
  pass before/after.
- Given a mutation fails validation/authorization or storage persistence, then
  no webhook event is queued/emitted and no partial outbox entry exists.
- Given all call sites, then no direct `emit_webhook` call remains outside the
  central event path (or every intentional exception is documented), enforced
  by a review/architecture test/search check.
- Given multiple families are migrated, then each slice preserves event
  ordering, signature payloads, retries and dead-letter behavior; tests cover
  both local and remote/durable delivery behavior.
- Given docs, then `docs/engineering/refactoring-roadmap.md` shows the completed family
  list and `docs/requirements.md`/webhook docs remain accurate.

## Test scenarios (written before implementation)

1. `tests/webhooks.rs`: block/database/share events delivered with unchanged
   payload/headers/signature; failure/rollback produces no event; existing
   page/comment/view/file events unchanged.
2. `tests/persistence.rs`/failure injection: failure after state mutation
   before commit does not emit/leak an outbox record.
3. `tests/architecture.rs` or a focused source test: no direct emission outside
   the central event boundary for migrated families.
4. Client/web regression: event-visible behavior and subscription delivery
   unchanged; optional webhook smoke.

## Design

- Extend `DomainEvent` with data-carrying variants for each family and central
  `notify` conversion to the existing webhook event payload; keep event
  construction near the use case so payloads carry actor/page correctly.
- Do not change the wire shape of existing event types unless a documented gap
  requires it. Start with block, then database, then share; add tests before
  moving each.
- Keep `write`/persistence explicit in the only place it is needed; document
  if folding it remains unnecessary.

## Plan

- [ ] Inventory direct emissions and verify event fixtures; add/extend tests
  for block first.
- [ ] Migrate block, database, share and remaining families one commit each,
  keeping `tests/webhooks.rs` green.
- [ ] Add guard against new direct emit calls; update roadmap/docs.
- [ ] Run webhook/web/persistence/architecture gates.

## Verification

- Every migrated family emits through the central event path with identical
  delivered payloads/signatures; failed mutations emit nothing; no direct call
  sites remain; docs updated.
