# Security hardening

This document records the authentication and outbound-request hardening
originating in the 2026-11-12 external reviews and maintained through later
security passes (specs 116, 127, 155, 273 and 288). It is the operator and
contributor reference for the server's security boundary.

Use the [security and privacy assurance register](security-assurance.md)
to review the evidence for a release candidate.

## 1. Authentication boundary

| Mode | Auth store | v1 API | v2 API | Demo owner token |
| ---- | ---------- | ------ | ------ | ---------------- |
| Local desktop | `NoAuthStore` | Public (in-process) | Public (in-process) | Registered |
| Self-hosted JSON | `NoAuthStore` | Public (local process) | Public (local process) | Registered |
| SQLite server | `SqliteStore` | Requires a session bearer token | Requires a session bearer token | **Not registered** |
| Tests / custom | `MemoryAuthStore` or another real store | Requires a session bearer token | Requires a session bearer token | **Not registered** |

- `/health` is public in every mode.
- `/ready` and `/metrics` are Axum operational routes and stay public; keep the
  listener behind the reverse proxy and do not publish the application port.
- `AuthStore::requires_auth()` is the single switch. Only `NoAuthStore`
  returns `false`; every production-capable store defaults to `true`.
- v1 and v2 both authenticate through
  `WorkspaceServer::authenticate_local_or_session`: a real store still requires
  its session bearer token, while the local `NoAuthStore` resolves the
  in-process owner so the desktop can call v2 without a login round trip.
- A bearer token that is supplied is always validated, including in local
  mode, so a wrong token is a `401` rather than a silent owner fallback.
- `WorkspaceServer::with_stores_and_auth` registers the demo owner connection
  only when `requires_auth()` is `false`. A real auth store cannot be bypassed
  with `Authorization: Bearer owner-token`.
- The remote desktop client attaches its session token to v1 as well as v2
  requests, so remote mode does not depend on the legacy public path.
- An unauthenticated `NoAuthStore` server refuses a non-loopback bind unless
  `ION_OF_NOTES_ALLOW_INSECURE_SERVER=1` is set explicitly. The static demo
  token is therefore not published to a network interface by accident.

### Deployment rule

The Caddy production stack must keep the application port internal. Caddy
terminates TLS and forwards the request; the application still enforces the
session token. The reverse proxy is not an authentication layer.

### Scoped integration tokens

Integration tokens are independent credentials (`ion_tok_<uuid>`), stored only
as SHA-256 hashes, with an owner-selected name, explicit scopes and optional
expiry (1–3650 days). They never inherit a session's capabilities: each scope
maps to a capability and the result is intersected with the member's role.
Supported scopes are `content:read`, `content:write`, `comments:read`,
`comments:write`, `users:read` and `users:email`. Token management
(`/api/v2/auth/tokens`) is refused to token-authenticated connections so a
compromised integration token cannot mint more credentials. Revocation is
immediate; tokens are not stored in the resolved-session cache. API token
rows live in SQLite (`api_tokens`, introduced in schema v5; current schema v6
adds desktop catalog metadata) and are removed with their account.

### Client-encrypted workspace vault (spec 596)

`ion-model` provides `EncryptedEnvelope`, `encrypt_workspace`,
`decrypt_workspace`, `encrypt_page` and `decrypt_page`. New envelopes derive a
256-bit key from the user's passphrase with Argon2id (16-byte random salt,
19,456 KiB memory, 2 iterations, parallelism 1), generate a fresh 12-byte
nonce, and encrypt with AES-256-GCM authenticated associated data that binds
the workspace id (and page id for page payloads). The stored envelope contains
only KDF parameters, salt, nonce and ciphertext; passphrase/key material stays
with the client. `PUT/GET/DELETE /api/v2/e2ee/vault` stores this opaque
envelope in collaboration state and the server validates only structure and
bounded KDF/ciphertext limits. This protects vault snapshots from a server
operator; it is **not** transparent encryption of the collaborative plaintext
workspace (CRDT, search, export and webhooks still need plaintext unless clients
use the opaque vault as their content container). Do not claim server-side
search or collaboration works on encrypted content.

### E2EE device identity and recovery (spec 605)

Devices use OpenMLS basic-credential Ed25519 signing keys and X25519 HPKE keys.
Enrollment requests are self-signed over the workspace/member/device/public
keys; after the first device, another active device of the same member must
approve via a separate signature. Revocation requires a signature from another
active device of that member. The server stores only public device records and
verifies signatures; private device keys are stored locally through
`CredentialStore` (native keychain or private fallback). HPKE envelopes
(RFC 9180, X25519/HKDF-SHA256/AES-256-GCM) and recovery bundles (Argon2id +
AES-256-GCM, AAD bound to workspace/member) remain client-encrypted. The
recovery endpoint stores only the opaque envelope. Device revocation and
recovery do not magically erase plaintext already decrypted by a compromised
device; see [the E2EE model](e2ee.md).

### Optional E2EE workspace boundary (spec 606)

`WorkspaceSettings.content_mode = e2ee` is explicit and only allowed for an
empty workspace; plaintext content routes are disabled in that mode so the
server cannot ingest plaintext through legacy endpoints. Page content is
encrypted client-side with per-page HKDF-SHA256 keys derived from a workspace
content key and AES-256-GCM AAD binding workspace/page ids. The server stores
only opaque blobs plus revision/timestamp/member metadata and returns `409` on
stale expected revisions. The local ciphertext cache (`EncryptedLocalStore`)
writes private `0600` JSON files under a `0700` directory and holds no keys or
plaintext. Mode switching back to conventional requires encrypted pages to be
deleted first. This is the storage/sync boundary for later ML S group key
distribution, attachments and encrypted CRDT (specs 607-609); metadata and
traffic patterns remain visible to the server.

### E2EE local search, history, export, AI and webhooks (spec 610)

E2EE search decrypts page records locally and uses the in-memory ranked search;
export decrypts into an in-memory workspace and reuses the Markdown/CSV export
tree; history versions are encrypted blobs stored privately in the local cache.
Local Ollama/AI is allowed in both modes, while server AI requires conventional
mode or explicit plaintext disclosure. Webhook event data is forced to `{}` in
E2EE mode, and encrypted page updates emit only metadata events. The web UI
keeps its reduced-trust notice (spec 604).

### Encrypted CRDT sync integrity (spec 609)

E2EE sync logs store only base64 ciphertext payloads and signed chain metadata.
Each update canonicalizes workspace/page/seq/key epoch/author/payload/previous
hash, signs it with the author device's Ed25519 key, and commits an entry hash
chained to the previous entry. The server validates the active device,
signature, hash and monotonic sequence before appending; clients still verify
the full chain locally because a malicious server can withhold or rewrite
history. Trusted heads are stored privately in the local ciphertext cache;
rollback (lower sequence), broken links and peer equivocation at the same
sequence fail closed. Withholding is detected when a peer/checkpoint head
advances beyond the local head without a verifiable contiguous chain.

### E2EE groups, sharing and key rotation (spec 608)

Each page uses an OpenMLS group (MLS 1.0, ciphertext-only wire policy, ratchet
tree extension in Welcome) with Ed25519 basic credentials binding the member and
device id. Adding a device emits a commit/Welcome; existing members process
commits and re-derive the epoch export key. Removing a device commits its
removal, marks it inactive and changes the epoch key so post-removal messages
cannot be decrypted by the removed device. E2EE page and attachment routes
enforce existing page shares for reads/writes/chunks and filter list
projections; existing plaintext identity/role rules and owner override still
apply. Key material remains client-side; the server stores only ciphertext and
public metadata.

### Encrypted attachments (spec 607)

E2EE attachments are client-encrypted in chunks (default 64 KiB) with
AES-256-GCM; nonces bind a random prefix plus chunk index and AAD binds chunk
order/count plus caller context. Filename and content type live in encrypted
metadata, not server records. Server attachment routes validate structure/size
bounds, enforce revisions and return opaque chunks only; no thumbnails,
transcoding or server-side media validation happens in E2EE mode. The local
ciphertext cache stores private attachment JSON without keys or plaintext.
Range/chunk retrieval cannot reveal plaintext bytes without the client key.

## 2. Sessions and passwords

- Passwords use Argon2id PHC strings; raw passwords are never stored.
- Session tokens are opaque, generated from OS randomness, and only their
  SHA-256 hash is stored.
- Sessions expire (`SESSION_DAYS`); expired sessions are deleted on lookup.
- Logout deletes the session. Sessions are resolved from the auth store on each
  request, so the runtime does not retain one connection object per login.
- Unknown-email logins verify a constant dummy Argon2id hash before returning
  the same `401`, reducing user-enumeration timing differences.
- The remembered remote session is written with mode `0600` on Unix; an
  existing file is tightened with `set_permissions` before the token is
  rewritten. On Windows the file is created empty, receives a protected
  owner-only DACL through `SetNamedSecurityInfoW` with
  `PROTECTED_DACL_SECURITY_INFORMATION` (`remote/windows_acl.rs`), and only
  then gets the token; inherited permissive ACEs are removed. A DACL failure
  aborts the save. Platform tests assert the Unix mode and the Windows ACE
  count/non-inheritance in the release matrix (spec-288). See ADR-015.
- `ConnectionKind` distinguishes a persisted session from the local demo owner;
  logout does not depend on a `"session-"` id prefix.

### Owner password

- Production server mode requires `ION_OF_NOTES_OWNER_PASSWORD` or
  `ION_OF_NOTES_OWNER_PASSWORD_FILE`.
- If neither is set, startup fails with a clear error.
- The development default (`change-me-now`) is only compiled into debug builds
  and is only used when `ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD=1` is set. A
  release build still fails when that variable is the only source.
- The account is seeded once. Changing the environment variable later does not
  reset an existing password; signed-in users can change their password and
  the owner can reset a member password (spec-152), while a lost owner password
  remains an operator/account migration.

## 3. Login rate limiting

Login attempts use a dedicated limiter, separate from the API budget:

| Key | Default | Purpose |
| --- | ------- | ------- |
| Client IP | 5 per minute | Stops one host from spraying accounts. |
| Normalized email | 5 per minute | Stops one account from being brute-forced. |
| Workspace login bucket | 100 per minute | Bounds total login work per workspace. |

The workspace bucket is charged once per attempt; the IP and account counters
are charged separately in the same call.

The Axum adapter uses `X-Forwarded-For` (first value) or `X-Real-IP` **only**
when the direct TCP peer is loopback or listed in
`ION_OF_NOTES_TRUSTED_PROXIES` (comma-separated IPs, or `*`). A direct public
client therefore cannot rotate its login bucket with a forged header. The
production Compose file gives Caddy the fixed address `172.30.0.2` on an
internal network and sets this variable to it, so each visitor keeps a distinct
login bucket. If Caddy runs elsewhere, set the variable to its address; leaving
it unset makes every request look like the proxy address.

The in-process maps purge expired windows at a size bound and deny fresh keys
while an attacker keeps them full. The shared SQLite limiter falls back to a
conservative local contingency if the store errors, instead of failing open.

## 4. Resource limits and timeouts

- The in-memory v2 request log is capped (`DEFAULT_REQUEST_LOG_CAP`, 1000
  entries); older entries are dropped.
- The Axum adapter applies a 30-second request timeout
  (`REQUEST_TIMEOUT_SECS`) on top of the existing body-size limit.
- Session connections are not retained in `runtime.connections`, so repeated
  logins do not grow the connection list.
- The API rate limiter remains the documented per-connection and
  per-workspace budget; a shared SQLite limiter is available for multi-instance
  deployments.

## 5. Webhook egress

Webhook URLs are validated in two layers:

1. **Creation-time policy** (`webhooks::is_allowed_url`):
   - HTTPS is accepted only for public hosts.
   - Loopback, private, link-local, unique-local, CGNAT (`100.64.0.0/10`),
     TEST-NET-1/2/3, benchmarking (`198.18.0.0/15`), IETF protocol assignments,
     6to4 relay, IPv6 documentation, 6to4, Teredo and reserved (`240/4`)
     addresses are rejected.
   - IPv4-mapped and IPv4-compatible IPv6 literals are normalized through
     `to_ipv4` first, so `[::ffff:127.0.0.1]` is treated as `127.0.0.1`.
   - Plain HTTP is only allowed for loopback when
     `allow_insecure_webhooks(true)` is set (development and tests).
2. **Delivery-time resolution and pinning** (`UreqWebhookSender`):
   - The destination host and its explicit URL port are resolved with
     `ToSocketAddrs`.
   - Any private/loopback/link-local/unspecified/multicast address fails the
     delivery before an HTTP request is made.
   - The validated addresses are injected into a custom ureq `Resolver`, so the
     HTTP stack does not perform a second DNS lookup. This closes the
     DNS-rebinding window between the check and the connection.
   - Redirects remain disabled.
   - The development sender (`UreqWebhookSender::new_development`) permits
     loopback for local tests.

Remaining limitation: the process still needs an operator-level egress policy
if the host network must be restricted beyond the IP checks.

## 5.1 Session cache

Resolved bearer sessions are cached in memory for 30 seconds (bounded at 1024
entries, FIFO). Logout removes the entry immediately; any other revocation is
observed within the TTL. The auth store remains the source of truth and a store
failure is still answered with 503.

## 5.2 WebSocket tickets

The WebSocket handshake accepts `Authorization: Bearer <session>` or a
single-use ticket from `POST /api/v2/realtime/ticket`. Tickets live 30 seconds,
are capped at 512 entries and are removed when redeemed. Session tokens are no
longer accepted as `?token=` in the socket URL, so they do not appear in proxy
logs, traces or browser history.

## 6. Operational checklist

- [ ] Set a strong owner password or mount a secret file.
- [ ] Keep the application port internal; expose only Caddy.
- [ ] Set or strip `X-Forwarded-For`/`X-Real-IP` at the proxy.
- [ ] Keep the SQLite database and `remote-session.json` on a private volume.
- [ ] Run `cargo audit --deny warnings` in CI and review Renovate updates for
      auth/HTTP dependencies.
- [ ] Back up the database and test a restore (see
      `docs/security/persistence-integrity.md`).
- [ ] Treat this build as an early-stage project until an independent security
      review covers auth, sessions and webhooks.

## 7. Known limitations

- Registration is invite-first and requires a single-use token issued by the
  owner for that member (`POST /api/v2/members/{id}/invite`); only its SHA-256
  hash is stored, it expires after 7 days and it is consumed on success
  (spec-155). Password change/reset revoke the member's sessions; email
  verification and self-service reset links use the [token service](../../src/server/services/email_tokens.rs) and require [delivery configuration](../operations/deployment.md).
- Remote clients require HTTPS/WSS outside loopback; plaintext is accepted only
  for localhost/127.0.0.1/::1.
- Uploads have a 5 MB per-file limit (video uses the 50 MiB shared media
  policy), a 1 GiB workspace quota, a 64-pending cap and expired/orphan
  cleanup; `/metrics` exposes usage.
- Recovered mutex poisoning is logged and counted in
  `ion_of_notes_poisoned_locks_total`.
- The browser UI is served from the same origin with a strict CSP; it uses
  `sessionStorage` Bearer tokens and no cookies.
- No external security audit.
- Webhook delivery runs outside the workspace mutex; only the synchronous
  `process_webhook_deliveries` test/tooling wrapper sends inline.
- All HTTP request parsing and response formatting live in the Axum adapter;
  the legacy parser/formatter and `serve_once` were removed (spec-378).
  `serve_on` and `--serve` use the Axum router.



### Desktop credential forms and remembered sessions

The Server settings form owns its password and invitation-token buffers.
They stay out of the shared rendering snapshot and command values. The form
discards credential undo history, and closing or replacing the session clears
the form buffers. The desktop writes a remembered token only when it accepts
the connection result. Errors reading, saving or removing the file are
reported separately from the active connection. The existing private file
permissions still apply.

## Remembered session credential store

The credential-store port (`src/credential_store.rs`) stores remembered remote
session tokens in Windows Credential Manager, macOS Keychain or Linux/BSD Secret
Service, with hashed server and account entry keys. On supported fallback paths,
including `ION_OF_NOTES_DISABLE_CREDENTIAL_STORE=1`, the token is stored in a
mode-0600 or owner-DACL companion file.

Checked reads resolve the credential without migrating it. Startup migrates a
legacy full-token file by first asking the credential store for the backend
outcome: only a native write (`CredentialWriteOutcome::Native`) is followed by
atomically replacing the private metadata with a token-free record and
reporting `Completed`. A private-file fallback is reported honestly as
`Fallback` with the fallback path (distinguishing provider unavailability from
explicit `ION_OF_NOTES_DISABLE_CREDENTIAL_STORE` disablement) and leaves the
legacy metadata unchanged so a later launch can retry native migration. If the
write fails, startup can reconnect with the original token, shows the
persistence error in Server settings and retries migration on a subsequent
launch. A failed replacement can leave a second copy in the credential provider
while preserving the original file. Logout attempts both local removals and
reports a partial failure. Fallback paths are logged without token contents.

Private files are staged with `create_new` at mode `0600` / owner DACL, synced
and renamed atomically. Store startup sweeps crash-left `.ion-credential-*.tmp`
regular files in the credential directory without following links or touching
unrelated entries (spec-417).

The release assurance matrix runs the credential tests on Windows and Linux.
The integration tests cover an injected provider failure, a system-store round
trip and the Windows file-sharing failure that can block metadata replacement.
Set `ION_OF_NOTES_DISABLE_CREDENTIAL_STORE=1` for a run that explicitly
exercises the companion-file path (specs 362 and 384).

### Temporary video playback files

The desktop stages downloaded videos in `media-staging/` beside the active
profile's workspace file. Each session and playback request has its own
directory. Unix directories use mode `0700` and files use `0600`. On Windows
both directories and files use the current user's DACL.

A failed, cancelled or stale handoff releases its staging files. After a
successful handoff, the player may still need the file after logout or window
close. Those files are eligible for cleanup 24 hours after staging. Startup
checks a bounded number of owned entries and leaves locked entries eligible
for a later run. It preserves unrecognized entries and links. Media already
opened or copied by an external player is under that player's control
(spec-388).


## Webhook egress allowlist

Set ION_OF_NOTES_WEBHOOK_ALLOWED_HOSTS to a comma-separated list of hostnames, *.subdomain patterns or * to narrow outbound webhook destinations. The allowlist is enforced at subscription validation and again at delivery; it is an intersection with the existing public-address/SSRF rejection and cannot authorize private or loopback targets (spec-363).

## Multi-node session and authorization consistency (spec-406)

In cluster mode every request reloads authoritative workspace and collaboration state from the shared store while holding the workspace lease. Session resolution reads the shared `AuthStore`; logout, password reset, account deletion and member-session revocation publish an auth invalidation event and clustered nodes clear local 30-second session/ticket caches before resolving again. Share/member changes trigger an access reload. A token revoked on node A is rejected with 401 on node B, and a page share removed on node A yields 403 on node B. WebSocket login pulls pending cluster events and reloads state before accepting connections; browser realtime tickets remain local unless a shared ticket adapter is added, so multi-node browser reconnects should use a sticky node or header-token client until then.

## Backup security boundaries

A workspace bundle is integrity-checked with SHA-256 and a `COMMITTED`
marker, not authenticated; protect it with filesystem permissions and offsite
repository encryption. Restic encrypts backup repositories client-side, but
encryption does not replace E2EE of the active workspace, and an immutable or
append-only destination with separate admin credentials is required to resist
ransomware or a compromised server deleting history (specs 601-603).
