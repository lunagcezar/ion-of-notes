# Spec 229 - Search request lifecycle

The search state tracks the latest successful query and workspace version
separately from requests waiting for the worker. Only matched results are
shown. Temporary failures are retried on a bounded cadence.

## Acceptance criteria

- Given a failed request, when its retry delay expires, then the same query
  can be dispatched again.
- Given a request in flight, then further redraws cannot enqueue duplicate
  searches, and the latest query is eligible after the request completes.
- Given a changed workspace version, then an older response cannot populate
  the current search view.

## Verification

Test the public search lifecycle with explicit frame times and exercise
the existing desktop search integration tests.

The first test run failed to compile because the cache did not distinguish
requests from acknowledged results.
