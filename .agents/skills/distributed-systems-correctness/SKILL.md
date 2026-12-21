---
name: distributed-systems-correctness
description: Design, review and test distributed ownership, fencing, consistent snapshots, idempotency, lease deadlines, concurrent initialization and real-adapter failure interleavings. Use when code coordinates writers across processes or claims to isolate, order or deduplicate durable state.
---

# Distributed systems correctness

Use this skill for multi-node servers, background workers, coordination leases,
shared event logs, realtime fan-out or any adapter that claims ownership,
isolation, ordering or idempotency.

## Core questions

1. **What is the final durable acceptance point?** Validation of a lease,
   token, revision or ownership must occur inside the same transaction that
   writes application data, outcomes and publications. A coordinator-level
   check alone is insufficient.
2. **Can an expired writer still commit?** Carry a fencing token and expected
   durable revisions through every mutation and CRDT/document write. Reject
   stale tokens atomically before commit; reject after waiting on locks too.
3. **Do concurrent readers see one commit?** Load mutually dependent metadata,
   rows and history through one repeatable-read transaction. Prefer a combined
   snapshot port over separate loads.
4. **Are ownership generations never reused?** Keep released ownership rows or
   a monotonic sequence/token so delayed release or renewal from an old period
   cannot affect a newer lease.
5. **Does the timeout cover every blocking stage?** Pool checkout, database or
   network connect, lock acquisition, retries and commit checks all consume the
   same deadline. Use a monotonic local clock for elapsed deadlines.
6. **Whose clock decides expiry?** Shared store time is authoritative for
   lease/worker expiry; individual node wall clocks are only a hint.
7. **Are discontinuities explicit?** Event subscriptions and replay must signal
   a reset/history gap instead of silently skipping events. Durable
   idempotency identities must outlive event retention when retries can arrive
   later.
8. **Is initialization idempotent under concurrency?** Lock and initialize
   missing shared state transactionally so simultaneous starters agree on one
   identity and state.
9. **Are integrations actually running?** Optional external suites must report
   skipped explicitly and fail when a required gate is requested without its
   configuration. A green test that returned early is not verification.
10. **Will it still work across versions?** Additive migrations must be
    readable/writable by the old node during rolling replacement; rehearse the
    old image against the new schema and document fail-closed restart behavior.

## Workflow

- Write a regression that reproduces the interleaving or durable inconsistency
  against the real adapter (PostgreSQL/Redis) and checks final stored state.
- Add transaction-level validation/token tests and deterministic lock/barrier
  or SQL-lock orchestration tests for concurrency paths.
- Verify that rejected operations leave no workspace, collaboration, CRDT,
  outcome or publication changes.
- Run required external gates with their REQUIRE environment variables and
  record exact commands, versions and artifact paths.
- Keep the failure mode and residual limitation in the review ledger and study
  guide rather than claiming more than was exercised.

See [deep code review](../deep-code-review/SKILL.md) for the review-ledger rule
that coordinator assertions are insufficient without a durable-result check.
