# Spec 0674 — Client server-endpoint failover and server settings UX

## Purpose and evidence

The user plans to run redundant Linux and Android server nodes and asked how
the client behaves when one node or IP goes offline, together with a better
failover experience in server settings.

## Scope

- Accept multiple server endpoints in one server URL field (comma, semicolon
  or newline separated, deduplicated, order = priority) and validate every
  endpoint with the existing TLS/loopback rules.
- Persist the configured endpoints and the last known-good endpoint in the
  remembered remote session (backward compatible with older single-URL session
  files); attempt the last-known-good node first on restore, then the
  configured order.
- Login and remembered-session restore try every configured endpoint until one
  succeeds; failure reports include the attempted endpoints.
- Runtime transport failover for REST/media/CRDT/WebSocket: on a transport error
  or 502/503/504 response, try the next endpoint, remember the working active
  endpoint in a shared endpoint pool, and let the WebSocket reconnect loop use
  the same pool. HTTP 4xx responses do not fail over.
- Server settings/onboarding UX shows endpoint guidance, the active node and a
  failover-connected status when the active node differs from the first
  configured primary; account operations and browser-settings links use the
  active endpoint.
- Document the failure semantics, Android/Linux node topology (`adb reverse`
  to host PostgreSQL/Redis with PostgreSQL content storage) and operator
  procedure in `docs/operations/multi-node.md` and the study guide.

## Acceptance criteria

- `parse_server_endpoints` rejects empty/invalid input, preserves order and
  deduplicates; existing single-URL behavior remains valid.
- Remembered sessions serialize/deserialize older files without new fields and
  match any configured endpoint when filtered.
- `login_endpoints` and `build_remote_desktop_endpoints` succeed when the first
  endpoint is unreachable and a later node is healthy.
- A live `RemoteRest` fails over from an aborted first node to a second live
  node and updates `base_url()`; WebSocket ready/change delivery uses the
  failover pool.
- UI renders the endpoint failover guidance and active/failover status; locale
  keys exist in `en`, `pt-BR` and `eo`.
- Existing single-node remote, credential and UI tests stay green.

## Test scenarios

- `tests/remote.rs`: endpoint parsing/validation, failover session roundtrip,
  login/restore failover, runtime REST failover after node abort, WebSocket pool.
- `tests/credentials.rs`: legacy session compatibility and credential-store key
  stability under failover metadata.
- Desktop visual/remote tests: failover field guidance and connected status.

## Verification

- `cargo test --offline --test remote` passed (47 tests), including endpoint
  parsing/validation, failover session roundtrip, login failover, runtime REST
  and media failover from an aborted/503 node, WebSocket pool connection,
  desktop failover settings status, and existing remote tests.
- `cargo test --offline --test credentials` passed (9 tests), including token
  storage under the primary endpoint key with failover metadata.
- `cargo test --offline --test i18n` passed (10 tests).
- `cargo test --offline --features desktop --test visual_matrix
  server_settings_render_localized_labels` passed.
- Full gate runs at the end of the batch.
