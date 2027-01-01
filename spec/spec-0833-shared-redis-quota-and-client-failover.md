# Spec 0833: Shared Redis quota scenario and real client failover

## Purpose and scope

Close R32-07 Redis/topology follow-up. Configure Redis shared rate limits via
environment (`ION_OF_NOTES_RATE_LIMIT_CONNECTION`,
`ION_OF_NOTES_RATE_LIMIT_WORKSPACE`,
`ION_OF_NOTES_RATE_LIMIT_WINDOW_SECS`), exercise a 10-request shared workspace
quota across Linux and Android nodes (6 + 4 accepted, next on each returns 429,
next window resets), and add a real Rust remote client automatic failover test
against a stopped primary node with a shared durable store.

## Evidence used

- R32 suggested quota scenario and note that the Android rehearsal only proved
  shared Redis keys, not functional shared quota/client failover.
- Existing `Client` endpoint failover and Redis rate-store adapters.

## Acceptance criteria

- **Given** two servers sharing Redis with workspace limit 10, **then** 6
  Linux + 4 Android requests succeed, the next request on either returns 429
  `rate_limited`, and the next fixed window accepts both nodes.
- **Given** a real remote `Client` configured with two endpoints, **then**
  after the primary node stops it automatically uses the secondary endpoint,
  reads the primary-persisted page and performs a new write.
- **Given** the Linux+Android rehearsal, **then** quota scenario runs and
  passes with logs preserved and no panics.

## Test scenarios

- `tests/redis_limits.rs::redis_shared_workspace_quota_is_enforced_across_two_servers_and_resets`
- `tests/remote.rs::real_client_fails_over_after_primary_node_stops_with_shared_store`
- `bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --profile debug --output target/android-node-r32-quota --skip-build`

## Plan and task list

1. Configure shared Redis limits from environment in server composition.
2. Add two-server Redis quota regression and real-client shared-store failover
   regression.
3. Add quota scenario to Android/Linux rehearsal and verify physical run.

## Verification

- Redis opt-in quota regression passed with disposable Redis: 6+4 accepted,
  both nodes 429 `public_api_space_request_rate_limit`, reset accepted.
- Real remote failover regression passed: primary created page, stopped,
  client switched to secondary, read persisted page and wrote another; shared
  SQLite reopened with both.
- Physical SM-X230 rehearsal passed `redis-shared-quota` with limit 10/6s and
  `target/android-node-r32-quota/summary.json` clean.
