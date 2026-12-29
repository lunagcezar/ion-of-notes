# spec-175 - Local v2 authentication for comments and blocks

- Status: implemented (2026-12-01)
- Related: `spec-030`, `spec-039`, `spec-073`, `spec-174`

## Purpose and scope

Submitting a block comment from the desktop failed with
`v2 request requires a bearer token`. The local desktop client is built with
`Client::new` and has no session because it talks to the in-process
`NoAuthStore`; the client refused to build any v2 request and the v2 pipeline
also demanded a bearer token even in local mode. This spec makes local v2
authentication use the same `authenticate_local_or_session` seam as v1 while
keeping production stores strict.

## Acceptance criteria

A1. **Given** a desktop `Client::new` over an in-process server, **then** v2
requests are built without an `Authorization` header instead of failing with
`MissingToken`.

A2. **Given** a `NoAuthStore` server, **then** tokenless v2 requests resolve the
in-process owner and a block comment can be created.

A3. **Given** a production-capable auth store, **then** a tokenless v2 request
is still rejected with `401 unauthorized`.

A4. **Given** a remote desktop client, **then** its session bearer token is
still attached to every v2 request (unchanged).

A5. **Given** the local desktop, **then** block comments, counters and markers
work without configuring a server login.

## Test scenarios

- `tests/client.rs`: `local_v2_client_uses_the_in_process_owner`.
- `tests/client.rs`: `tokenless_v2_client_is_rejected_by_an_authenticated_server`.
- `tests/comments.rs`: `local_client_can_comment_on_a_block_without_a_token`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `Client::v2_request` always adds `ion-of-notes-version`; it adds
  `Authorization: Bearer` only when a token is present.
- The v2 pipeline calls `authenticate_local_or_session`, which delegates to
  `authenticate_bearer` when `AuthStore::requires_auth()` is true or when the
  request already carries a bearer token; otherwise it resolves the registered
  local owner connection. A wrong token is therefore never accepted.
- No demo token is injected into a client used with a real auth store; the
  local fallback stays a server-side decision.

## Plan / tasks

- [x] Stop failing client-side when a local client has no token.
- [x] Route v2 authentication through the shared local/session seam.
- [x] Cover the local block-comment path and the production rejection.
- [x] Update security, architecture, authorization and API docs.
