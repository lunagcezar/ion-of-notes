# Spec 588 — Scoped integration tokens

## Scope and evidence

The audit recommended integration credentials with scopes independent of
interactive sessions. Sessions were the only bearer credential and carried
their full member role; integrations could not be least-privilege or revoked
separately.

## Acceptance and tests

- Given a signed-in member and a valid token request (`name`, non-empty valid
  scopes, optional expiry 1–3650 days), when `POST /api/v2/auth/tokens` runs,
  then the response returns the raw `ion_tok_<uuid>` token once and a token
  record is persisted with only its SHA-256 hash.
- Given invalid scopes, empty names, empty scope lists or out-of-range expiry,
  then creation returns `400`.
- Given a token with `content:read`, then reading the workspace succeeds while
  page creation is refused (`403`); `content:write` grants update/insert
  content capabilities; all capabilities are intersected with the member's
  role.
- Given the token list, then only safe metadata (id/name/scopes/timestamps) is
  returned; neither raw tokens nor hashes appear.
- Given token revocation via `DELETE /api/v2/auth/tokens/{id}`, then the next
  request with that raw token returns `401`; expired tokens also return `401`.
- Given a token-authenticated connection, then token management endpoints return
  `403` so a token cannot mint or revoke other tokens.
- Given SQLite, then `api_tokens` is created by schema migration v5, survives
  reopen, and is removed with the owning account; memory and PostgreSQL
  adapters implement the same port.

## Plan

Add `ApiToken*` types and scope validation to `auth.rs`, extend the `AuthStore`
port and memory/SQLite/PostgreSQL adapters, resolve API tokens to scoped
`ConnectionKind::Api` connections, add the token management v2 routes and
policy entries, document the security model, and cover scoping, hashing,
listing, expiry/revocation and SQLite persistence.
