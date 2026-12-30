# Spec 0719 — In-memory mutation identity retention

## Purpose and evidence

R22-04 reproduced a duplicate page creation after the in-memory response
cache evicted the original reply. An accepted key must remain identifiable
for the configured retry window regardless of response eviction.

## Acceptance criteria

- Given a committed keyed mutation whose cached response was evicted, when
  the caller replays it with the same payload, then the result identifies
  the prior commit and does not apply the mutation again.
- Given an evicted response and a different payload using its key, then the
  server returns a conflict for the same retry window.
- Given a full identity ledger, then new keyed requests receive overload
  before mutation. Existing keys remain available until retention expires.

## Test scenarios and plan

1. Exceed the in-memory response entry budget and replay the first operation
   with its original payload and with a changed payload.
2. Retain only the committed identity and revisions in a bounded ledger.
   Expire those entries by the same rule as in-memory responses.
3. Verify the existing retry contract and eviction metrics. The in-process
   server test covers the changed boundary without a new listener.

## Verification

Before the fix the in-memory test received `201` and a new page after the
response was evicted. The corrected server returned the committed-outcome
error for a matching retry, returned `409` for a changed payload and
preserved the workspace snapshot exactly. The workspace all-targets suite,
formatting and both Clippy profiles passed. The server-only manifest still
emits the existing unused `url` dependency warning.
