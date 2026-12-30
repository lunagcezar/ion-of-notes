# Spec 0720 — Durable mutation retention

## Purpose and evidence

R22-05 found that durable receipt pruning leaves committed HTTP mutation
outcomes indefinitely. Replaying after configured expiry must release both
records while protecting outcomes involved in unfinished publication.

## Acceptance criteria

- Given a durable keyed HTTP operation past its retention window, when there
  is no pending publication and cleanup runs, then the key is reusable.
- Given a workspace with pending publication, when the same cleanup runs,
  then committed outcomes still needed for reconciliation remain available.
- Given a durable receipt loaded into the response cache, when the original
  lifetime expires, then the cache stops replaying it.
- Given a legacy HTTP outcome, then retention uses its linked receipt's
  timestamp when available and otherwise starts at the first cleanup.
  WebSocket CRDT outcomes retain their independent lifecycle.

## Test scenarios and plan

1. Age both SQLite records, verify the pending publication guard, complete
   publication, prune and reuse the key with a different request after
   restart. Assert the exact persisted titles.
2. Give the receipt and outcome one acceptance timestamp and apply expiry
   at both the durable and cache boundaries.
3. Verify SQLite and the PostgreSQL adapter build. Keep the external-adapter
   runtime status explicit.

## Verification

The SQLite regression initially failed because the committed outcome survived
the receipt cleanup. It passed after the change, including checks for the
shared timestamp, legacy receipt timestamp backfill, pending publication,
key reuse and exact durable titles. The cache regression verifies expiration
against the original durable timestamp even after loading the receipt.

The workspace all-targets suite, formatting and both Clippy profiles passed.
The PostgreSQL source built with `cargo check --locked --tests --features
postgres`. A disposable PostgreSQL 16 instance passed
`cargo test --locked --no-default-features --features postgres --test
postgres_store postgres_mutation_conformance_when_configured` with
`ION_OF_NOTES_POSTGRES_TEST_URL` set.
