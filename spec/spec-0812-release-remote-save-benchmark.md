# Spec 0812: Release benchmark for the complete remote save path with idempotency

## Purpose and scope

Address R31 §10.1/§10.6 follow-ups. Add an opt-in release benchmark that uses
the real remote client (`update_page_v2` with automatic `Idempotency-Key`) and
the incremental confirmation endpoint after each save, measuring request bytes,
confirmation bytes vs full workspace bytes and p50/p95 end-to-end latency on a
configurable large workspace. Remote state now tracks the collaboration
confirmation cursor and sends it on subsequent saves; E2EE conflict buttons
also use the shared conflict-resolution policy from spec 0810.

## Evidence used

- R31 methodology note: existing 10k mutation benchmark used a manually built
  V2 PATCH without client idempotency and without the confirmation request.
- Spec 0809 incremental confirmation endpoint and remote worker change.

## Acceptance criteria

- **Given** `ION_OF_NOTES_RELEASE_PERF=1`, **then** the benchmark builds a
  configurable workspace (default 10,000 pages), starts a real Axum server and
  uses `Client<RemoteRest>` for PATCH + incremental confirmation.
- **Given** each save, **then** the v2 client attaches an idempotency key,
  confirmation has `reset_required = false`, changed page payload is applied
  from the base and page count/title match.
- **Given** results, **then** request bytes, confirmation bytes, full
  workspace bytes and p50/p95 ms are printed.
- **Given** default gates, **then** the benchmark returns immediately without
  the opt-in variable.
- **Given** remote saves, **then** the application reuses the returned
  collaboration cursor on later confirmations.

## Test scenarios

- `tests/release_perf.rs::release_remote_incremental_save_with_idempotency_benchmark`
- Reduced debug verification with `ION_OF_NOTES_RELEASE_PERF_REMOTE_PAGES=200`
  and `...REMOTE_MUTATIONS=2` passed: request 1,049 bytes, confirmation 6,026
  bytes vs 207,013-byte workspace, p50/p95 9.141 ms.
- Default release execution recorded in spec 0818.

## Plan and task list

1. Add optional-cursor confirmation client method and remote state cursor.
2. Add the release remote save benchmark with real Axum/RemoteRest traffic.
3. Run reduced benchmark and commit docs.

## Verification

- Green reduced run: 200-page workspace, 2 saves through real HTTP client,
  confirmation 34x smaller than workspace, titles/pages verified.
