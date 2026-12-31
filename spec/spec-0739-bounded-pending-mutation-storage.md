# Spec 0739: Bounded pending mutation storage

## Purpose and scope

Close R24-09: the client retained pending mutation identities in an unbounded
map keyed by the full method/path/body string. Repeated unavailable responses
retained every request body indefinitely. Pending identities now live in a
bounded store keyed by a SHA-256 request fingerprint with explicit entry/byte
budgets, server-compatible retention, observable statistics, and fail-closed
capacity handling that never evicts an uncertain identity.

## Evidence used

- R24-09 inspection/measurement: 512 unavailable 16 KiB requests raised RSS
  from ~15.8 MiB to ~31.9 MiB while HTTP 400 controls did not grow.
- Specs 0733, 0735 and 0736 pending identity lifecycle and binary-aware
  fingerprints.

## Acceptance criteria

- **Given** pending identities, **then** the store retains only digest keys,
  idempotency keys, timestamps and byte accounting, never full request bodies.
- **Given** configured entry or byte limits are reached, **then** a new
  uncertain intent fails with `ClientError::PendingLimit` and existing
  identities are not evicted.
- **Given** a pending identity is completed, reconciled or rejected
  definitively, **then** it is removed from the store.
- **Given** identities older than the retention window, **then** they expire
  and release capacity without reusing a completed identity.
- **Given** `pending_mutation_stats`, **then** entries, bytes, limits,
  retention, oldest age, expired, completed and capacity-rejection counts are
  exposed.

## Test scenarios

- `tests/client.rs`:
  `pending_mutation_store_enforces_explicit_budget_and_retention`
- Existing client/comment upload tests verify successful completion removes
  pending entries.

## Plan and task list

1. Add the red bounded-store regression with 16 KiB payloads, small configured
   budgets, capacity failure, identity reuse, expiry and metrics.
2. Add `PendingMutations` with digest keys, explicit default/configured limits,
   retention purge, fail-closed capacity and stats.
3. Route request identity allocation/removal through the store and expose
   configuration/stats from the client facade.
4. Run client tests; update docs/changelog/index.

## Verification

- Green: client suite passes; four pending intents retain well under the 2 KiB
  configured budget despite 16 KiB bodies, overflow fails closed and expiry
  releases capacity.
