# Spec 0721 — Strict idempotency response cache budget

## Purpose and evidence

R22-06 showed that an oversized response can occupy the response cache by
itself and exceed the configured byte limit.

## Acceptance criteria

- Given a response larger than the total byte budget, when the mutation
  commits, then the response bypasses the cache and existing cached responses
  remain available.
- Given a reduced budget smaller than the only cached response, when the
  cache is reconfigured, then the singleton is evicted.
- The in-memory mutation identity remains available after either case.

## Test scenarios and plan

1. Configure a budget that admits an ordinary page, then create a large page
   with a second key. Verify the first response still replays and the second
   mutation is acknowledged without duplication.
2. Lower the byte budget below the singleton and verify the byte count.
3. Run the in-process API test and the workspace suite. No new process seam
   is introduced.

## Verification

The targeted test failed before the fix with 13,128 bytes charged against
a 4,096-byte limit. It passed after the oversized response bypassed the
cache, the small response replayed and shrinking the budget removed the
singleton. The intentional lack of a cached reply still preserved mutation
identity for both writes. The all-targets suite, formatting and both
Clippy profiles passed.
