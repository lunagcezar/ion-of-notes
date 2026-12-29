# Spec 473 - Independent multi-node container rehearsal and readiness evidence

## Purpose and scope

Run the spec 470 multi-node scenario matrix against independent server
containers, real PostgreSQL and Redis services and a shared content volume, then
record the evidence and update readiness gates honestly. The rehearsal script is
kept as a repeatable local/CI-runnable smoke test. Android physical-device
checks remain outside this spec.

## Evidence

- Spec 470 defined the scenario matrix and evidence rules while marking Runtime
  verified and Operationally verified pending.
- Spec 472 implements production shared PostgreSQL coordination adapters,
  shared content directory selection, startup wiring, readiness probes and
  synchronous-store safety in async handlers.
- The rehearsal was run on 2026-12-21 with the source at spec 472 (commit
  follows this verification) in Docker Desktop, PostgreSQL 16.16, Redis 7.4.12
  and a re-tagged external server image. `target/multi-node/summary.json`
  records the machine-readable result; node logs are in
  `target/multi-node/node-a.log` and `node-b.log` (ignored build artifacts).

## Acceptance criteria

- Given `scripts/powershell/smoke-multi-node.ps1`, then it creates isolated Docker
  network/volumes, starts PostgreSQL and Redis, prepares a shared content volume
  owned by the server user, builds or uses the external server image and cleans
  up every container, network and volume in a `finally` block.
- Given incomplete multi-node environment variables, then each node startup
  probe exits non-zero with the specific validation message (missing node id,
  missing Redis URL, local media).
- Given two independent nodes, then a session created on node A works on node
  B, revoking on A is rejected on B, page writes propagate both ways,
  B-seeded CRDT state converges with an A REST replacement, a 2.5 MiB upload on
  A returns exact 206 range and full bytes on B through the shared content
  volume, and the stored content digest is recorded.
- Given a quiesced two-node cluster, then PostgreSQL `pg_dump` and a content
  volume archive restore into fresh PostgreSQL/content storage; restored nodes
  serve accounts, page history, exact media bytes and accept a cross-node
  post-recovery edit; a second backup after that edit restarts successfully.
- Given injected failures, then Redis outage flips `/ready` to 503 and recovers;
  stopping node B preserves an A edit for B after restart; an injected invalid
  CRDT event triggers reset recovery on B; stopping PostgreSQL makes API and
  readiness return 503 without local fallback and both recover after restart.
- Given a rolling replacement, then node B is removed and recreated from a
  reloaded image while node A keeps accepting writes; node A is then replaced
  while node B remains healthy; acknowledged edits survive both replacements.
- Given the recorded evidence, then `docs/operations/multi-node.md` marks Runtime verified
  and Operationally verified complete with the exact scope and residual
  limitation (rolling replacement used the same schema version), and
  `tests/docs.rs` enforces the updated status.

## Test scenarios (written before implementation)

1. `pwsh -File scripts/powershell/smoke-multi-node.ps1` runs startup rejection checks,
   cross-node auth/pages/CRDT/media, backup/restore with second backup,
   Redis/PostgreSQL/node failure injection, malformed event recovery and rolling
   container replacement, writing `target/multi-node/summary.json`.
2. `tests/deployment.rs`
   `multi_node_rehearsal_script_covers_the_operational_matrix` asserts the
   script contains every required scenario and cleanup step, and that docs
   reference the rehearsal.
3. `tests/docs.rs`
   `multi_node_operations_guide_covers_prerequisites_and_recovery` requires the
   guide to name the rehearsal evidence and the recorded readiness status.
4. Re-run `pwsh -File scripts/powershell/smoke-external.ps1` and the PostgreSQL/Redis
   adapter tests after the adapter changes.

## Verification recorded (2026-12-21)

| Scenario | Result |
| --- | --- |
| Startup rejects missing node id / Redis URL / local media | Passed (exit 1 each with specific error) |
| Two-node startup and `/ready` | Passed (PostgreSQL 16.16, Redis 7.4.12) |
| Cross-node session and revocation | Passed |
| Cross-node page create/edit/read | Passed |
| Authoritative CRDT replacement convergence | Passed |
| Bounded media upload and exact 206 range on peer | Passed (2.5 MiB, digest recorded) |
| Backup/restore into fresh PostgreSQL/content volumes and post-recovery edit | Passed |
| Second backup and restart after post-recovery edit | Passed |
| Redis outage readiness failure and recovery | Passed (503 then 200) |
| Node B stop/write/restart recovery | Passed |
| Malformed event reset recovery | Passed (node B logs show invalid-event reset) |
| PostgreSQL outage fail-closed and pooled recovery | Passed (API and `/ready` 503 then recovery) |
| Rolling replacement of node B then node A | Passed (same schema version, re-tagged image) |

Residual limitation: the rolling replacement used two tags of the same schema
version, so cross-version N→N+1 migration rehearsal and physical Android device
checks remain follow-up verification items.

Status note (2026-12-21, spec 474): the cross-version v6→v7 rolling migration
rehearsal is now implemented and passed via
`scripts/powershell/smoke-rolling-migration.ps1`; physical Android device checks remain
pending.

## Plan / tasks

- [x] Add repeatable multi-node container rehearsal script with cleanup and
      summary evidence.
- [x] Add deployment/docs assertions for the rehearsal and status.
- [x] Run the rehearsal and record scenarios/versions/digests.
- [x] Update readiness tables, deployment/testing/index/review ledgers, spec
      index and changelog.
