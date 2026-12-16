# Spec 223 - Durability acknowledgments

A flush reports the last workspace revision confirmed by the worker. A failed
partial write leaves the worker in an uncertain state until a complete snapshot
is committed. A barrier consumes the same timeout budget while waiting for
queue admission and for acknowledgment.

## Acceptance criteria

- Given a background storage failure, when a caller flushes the worker, then
  it receives the storage error, even if a later partial write succeeds.
- Given a successful full snapshot after failure, when the caller flushes
  again, then it receives the recovered workspace revision.
- Given a worker that stops responding, when the flush deadline expires, then
  the caller receives a timeout rather than a durability acknowledgment.

## Plan and tests

1. Reproduce the conflated barrier result through the client and a failing
   snapshot adapter.
2. Track acknowledged revisions and pending storage errors inside the worker.
3. Run the persistence integration suite and the default test suite.

The first test failed to compile because the flush returned unit and could not
report a storage error or a revision. The timeout test holds the store behind a
channel and checks that an expired deadline returns an error and that a later
flush can confirm the write after the store is released.
