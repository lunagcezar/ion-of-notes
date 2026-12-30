# Spec 0718 — Typed page creation replay

## Purpose and evidence

R22-03 found that a keyed mutation can commit while storing its HTTP receipt
fails. On retry, the revisions-only response returns success but cannot
deserialize into the page accepted by the original endpoint.

## Acceptance criteria

- Given a committed keyed page creation with a missing receipt, when the
  caller repeats the request after restart, then the server returns the
  original typed page even if the page has since changed.
- Given an old outcome without response data, when the same request is
  replayed, then the caller receives a structured committed-outcome error
  and no resource is duplicated.
- Given a different request using the same key, when the server finds the
  mutation outcome, then the existing conflict response applies.

## Test scenarios and plan

1. Extend the SQLite receipt-failure test to decode the page after an
   intervening edit and a restart.
2. Prepare the page response before the durable write and retain it in the
   same transaction as the mutation outcome.
3. Verify existing cluster acknowledgement recovery and real-listener
   restart tests. Document recovery for old records or other routes lacking
   a prepared response.

## Verification

The SQLite regression failed to decode the replay as a page before the
fix because the response contained only revisions. It passed after
retaining the original response, including an intervening edit and a
fixture simulating an older outcome without a response.

The all-targets suite, formatting and both Clippy profiles passed. The
PostgreSQL test suite compiled with `cargo check --locked --tests --features
postgres`. Live PostgreSQL was unavailable in this run. The SQLite
cluster restart and real-listener smoke tests ran in the workspace suite.
