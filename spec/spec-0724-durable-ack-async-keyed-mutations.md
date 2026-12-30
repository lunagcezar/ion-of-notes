# Spec 0724: Durable acknowledgement for asynchronous keyed mutations

## Purpose and scope

Close R23-01: when async persistence was enabled, a keyed v2 mutation could
return HTTP 201 and store its HTTP receipt even though the background
transaction failed and rolled back the workspace effect. Wait for the async
persistence barrier before publishing a keyed mutation receipt, recover the
last durable state on failure, and clear a previous worker failure with a full
snapshot before admitting a new keyed mutation.

## Evidence used

- R23-01 reproduction (10/10): async create-page returned 201 while SQLite
  contained no page; replay returned 201 from the stored receipt.
- Specs 0697/0718 mutation outcome/receipt persistence.

## Acceptance criteria

- **Given** async persistence and an outcome-insert failure, **when** a keyed
  page creation is dispatched, **then** the request returns 503, no receipt is
  stored, and durable storage contains no page.
- **Given** the failure is removed, **when** the same keyed request is retried
  on the same server or after restart, **then** exactly one page is persisted
  and replayed without duplication.
- **Given** a previous async worker failure, **when** a new keyed mutation
  arrives, **then** a full snapshot clears the failure latch before admission.
- **Given** a keyed async mutation succeeds, **then** the receipt is published
  only after the durable write barrier acknowledges it.

## Test scenarios

- `tests/persistence.rs`:
  `async_keyed_mutation_does_not_publish_a_receipt_before_durable_commit`
- Existing background persistence failure/recovery tests.

## Plan and task list

1. Add the red SQLite async outcome-failure regression.
2. Flush async persistence before remembering a keyed response; recover durable
   state on failure.
3. Track the worker failure latch and clear it with a full snapshot before the
   next keyed mutation.
4. Run persistence and remote suites; update docs/changelog/index.

## Verification

- Red: async creation returned 201 and the page was absent from SQLite.
- Green: 503 with no durable page; same-server and restart retries persist and
  replay exactly one page.
