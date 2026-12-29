# Spec 572 — Browser entry at the server root

## Scope and evidence

The user observed a structured unknown-route response at the server root.
The Axum listener already serves the browser workspace at `/app`.

## Acceptance and tests

- Given a running Axum listener, when a browser visits `/`, then the server
  redirects it to `/app` and the browser workspace loads.
- Given an unknown API path, when an API client requests it, then the
  structured not-found response remains available.

Exercise the HTTP redirect and destination through the real-listener smoke
test. Keep the redirect relative so it uses the incoming origin.

## Plan

Reproduce the 404 with the listener smoke test, add the redirect to the
shared Axum router, and document the browser entry point.

## Verification

The real-listener test reproduced the 404 before the router change.
`cargo test --locked --test smoke --test web --test docs` passed on Windows
with the temporary directory selected through `ION_OF_NOTES_DATA_DIR`.
