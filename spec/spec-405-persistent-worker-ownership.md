# Spec 405 — Persistent worker ownership and recovery

## Purpose and evidence

Every node currently runs the same webhook worker loop. With multiple nodes,
both would flush and send the same outbox work. ADR-023 requires expiring job
leases with explicit ownership, renew, fencing and recovery after a worker
stops.

## Acceptance criteria

- `WorkerCoordinator` claims `JobLease`s with `(job_id, owner, generation,
  expires_at)`, renews only a live matching lease, releases only the current
  generation and reports the active owner; expired leases can be claimed by
  another node with a higher generation.
- The webhook worker loop claims `webhooks:<workspace>` before flushing and
  sending when cluster wiring is present; it skips the cycle if another node
  owns the lease and releases the lease after applying results.
- Before applying delivery results, the worker renews its lease; a stale worker
  that lost ownership discards its results instead of overwriting a takeover
  worker's state.
- A lease claim failure/timeout leaves the work for another cycle rather than
  duplicating delivery.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `worker_leases_prevent_duplicate_work_and_recover_after_expiry`.
- Existing `tests/webhooks.rs` worker/outbox/retry suite remains green without
  cluster wiring.

## Design

Add `src/cluster/workers.rs` with the lease trait and deterministic in-memory
adapter using caller-supplied logical clock milliseconds (no wall-clock
assertions). Add server methods `claim_worker_job`, `renew_worker_job`,
`release_worker_job`; integrate into `spawn_webhook_worker`. Delivery semantics
remain at-least-once at the network boundary; ownership fencing prevents stale
state application.

## Plan / tasks

- [x] Implement worker lease claim/renew/release with generation fencing.
- [x] Integrate webhook worker ownership and stale-result fencing.
- [x] Add expiry/takeover/fencing regressions and commit.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster` including
  lease expiry, takeover, stale renew/release and server claim/release.
- Limitation: durable shared worker-lease adapter and real duplicate-delivery
  chaos run against external PostgreSQL/Redis remain operational follow-ups;
  lease contract and worker fencing are covered deterministically in-process.
