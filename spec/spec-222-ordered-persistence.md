# Spec 222 - Ordered asynchronous persistence

A local workspace uses one FIFO worker for ordinary page and block writes.
A saturated queue applies backpressure. A disconnected worker returns a
storage failure. The synchronous server path remains available when background
persistence is disabled.

## Acceptance criteria

- Given a slow store and a full queue, when a newer edit is submitted, then it
  cannot reach the store before older queued edits.
- Given pending edits when the workspace server shuts down, when it is dropped,
  then the worker drains accepted edits before the store is reopened.

## Plan and tests

1. Reproduce saturation through client page edits and a gated workspace adapter.
2. Compare the stored write sequence and reopen the last accepted page snapshot
   after shutdown.
3. Keep the existing five storage ports and the workspace API contract.

The regression test exercises the in-process client, worker, storage ports and
shutdown on their normal entry points.

The regression initially failed with edit 65 reaching storage before edits
1 through 64.
