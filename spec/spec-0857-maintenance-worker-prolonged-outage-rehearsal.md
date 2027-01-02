# Spec 0857: Maintenance recovery, worker lease recovery and prolonged outage rehearsal

## Purpose and scope

Close the R33 operational-recovery rehearsal gap. Add a deterministic
PostgreSQL integration scenario combining a crash-state deferred ownership
cleanup, expired worker lease, expired publication identity and protected
pending identity across an outage longer than the configured lease TTL; then
restart adapters, run bounded maintenance, verify cleanup pruning and worker/
workspace takeover. Extend the independent Docker two-node rehearsal to start
nodes with a 1-second maintenance/webhook interval and 2-second workspace lease
TTL, inject maintenance and expired worker state, verify background recovery,
and stop both nodes, PostgreSQL and Redis for a prolonged outage before
verifying acknowledged and post-outage writes and renewed maintenance/worker
recovery.

## Evidence used

- R33 operational follow-up: R32 rehearsals covered node, PostgreSQL and Redis
  outages and rolling replacement, but not periodic maintenance recovery,
  expired worker-lease takeover or a full-cluster prolonged outage with a
  short lease lifetime.
- Existing PostgreSQL ownership, maintenance, startup and worker fencing tests
  and the multi-node container rehearsal in `scripts/smoke_multi_node.py` and
  `scripts/powershell/smoke-multi-node.ps1`.

## Acceptance criteria

- **Given** a deferred workspace ownership cleanup and expired workspace lease
  surviving an outage longer than lease TTL, **when** maintenance runs after
  restart, **then** the deferred entry and lease are cleared and the workspace
  can be acquired by a new owner.
- **Given** an expired worker lease generation, **then** a live node claims a
  higher generation, stale renew/release is inert, and the owner state is
  recoverable.
- **Given** expired and pending publication identities, **then** bounded
  maintenance prunes only the expired identity and preserves pending work.
- **Given** the Docker rehearsal, **then** background maintenance recovers
  injected deferred cleanup and prunes an expired publication identity,
  expired webhook worker ownership is reclaimed with a newer generation, and
  after stopping both nodes plus PostgreSQL and Redis for longer than the
  configured lease TTL, acknowledged edits survive, post-outage writes
  replicate and maintenance/worker recovery resumes.
- **Given** recorded evidence, **then** the rehearsal summary reports timing
  configuration and all scenarios without claiming unrun Windows-native or
  independent-audit checks.

## Test scenarios

- `tests/multi_node_postgres/ownership.rs::postgres_prolonged_outage_recovers_maintenance_and_worker_ownership_when_configured`
- `bash scripts/bash/smoke-multi-node.sh` (same Python engine as PowerShell
  `scripts/powershell/smoke-multi-node.ps1` with mirrored scenarios)

## Plan and task list

1. Add the deterministic PostgreSQL prolonged-outage/maintenance/worker test.
2. Extend the Python and PowerShell multi-node rehearsals with
   `maintenance-recovery`, `worker-recovery` and `prolonged-outage`, enabling
   short maintenance/webhook intervals and lease TTL in the node environment.
3. Run the PostgreSQL test against a disposable container and the Docker
   two-node rehearsal; record evidence under `target/multi-node/summary.json`.
4. Update multi-node docs, requirements, ledger placeholders and commit.

## Verification

- PostgreSQL ownership test passed against PostgreSQL 16: deferred cleanup
  resolved, expired publication pruned while pending identity stayed,
  generation-8 worker takeover succeeded, stale generation-7 renew/release was
  inert, and a new workspace lease was acquired.
- Docker two-node rehearsal passed (`MULTI-NODE SMOKE PASSED`) on
  PostgreSQL 16.16 / Redis 7.4.12 with scenarios `maintenance-recovery`,
  `worker-recovery` (generation 43) and `prolonged-outage` (both nodes,
  PostgreSQL and Redis stopped 4 s; acknowledged and post-outage writes
  survived; maintenance/worker recovery resumed). Summary:
  `target/multi-node/summary.json`.
