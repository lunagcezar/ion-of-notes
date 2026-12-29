# Spec 362 - OS credential store integration for remembered remote sessions

Store the remembered remote session token in the operating system's credential
store when available (Windows Credential Manager, macOS Keychain, Linux Secret
Service, and Android Keystore if the Android spike proceeds) instead of relying
only on the private session file. Keep the hardened file as a documented
fallback where no store is available.

## Purpose and scope

- Introduce a credential-store port with platform adapters and an injectable
  fake for tests; the existing session format (server URL, email, token) remains
  logically the same.
- Save/load/clear lifecycle for login/logout/session refresh; migrate an
  existing private session file once, then stop using it (or keep a clearly
  documented fallback when the platform store fails/unavailable).
- Preserve Unix `0600` and Windows owner-only DACL protections on any fallback
  file; never log tokens or credential-store payloads.
- Handle unavailable/locked stores (headless CI, Linux without Secret Service)
  by falling back deterministically and reporting the chosen backend; allow an
  explicit opt-out if needed.
- Out of scope: storing workspace data, caching passwords, multi-account
  chooser, browser credential storage; Android adapter implementation waits for
  spec 361 go decision.

## Evidence

- `src/remote/session.rs` stores the remembered session file; Windows ACL and
  Unix permissions are implemented (specs 127, 288) and tested in
  `tests/remote.rs`.
- `docs/review-response.md` lists OS credential-store/keychain integration as a
  further hardening step.
- `proxy`/HTTPS enforcement and session login paths are in `src/remote/mod.rs`
  and `src/remote/realtime.rs`.

## Acceptance criteria

- Given a supported OS credential store (or the injected test store), when a
  user signs in and chooses to remember the session, then the token is stored
  in the OS store under a workspace/server-keyed entry, and no token is written
  to the fallback file.
- Given a remembered session, when the app restarts, then it retrieves the
  server URL/email from the existing non-secret memory/catalog/config and the
  token from the credential store, restoring the session (or clearing it on
  401 as today).
- Given logout or server disconnect, when the session is cleared, then the
  credential-store entry is deleted and the fallback file is removed/emptied;
  failure is surfaced without leaking secrets.
- Given the credential store is unavailable or returns an error, when the user
  saves/enables remember-session, then the app falls back to the private file
  with existing permissions/DACL and informs/documents the fallback; if the
  fallback also fails, no partial token file remains.
- Given an existing legacy session file, when the app starts and a credential
  store is available, then the token is migrated once and the legacy secret is
  removed or the migration outcome is reported safely.
- Given diagnostics/logs/tests, then tokens never appear in logs, panic
  messages, metrics or error strings; no non-secret data changes meaning.

## Test scenarios (written before implementation)

1. `tests/remote.rs`: fake credential store round trip, save/load/clear,
   fallback selected when store unavailable, migration from legacy file, logout
   invalidation, token-redaction assertions.
2. Platform-gated tests (opt-in): real Windows Credential Manager / macOS
   Keychain / Linux Secret Service integration where a runner provides it,
   following the existing release-matrix pattern.
3. `tests/security.rs`: fallback file still uses `0600` on Unix and owner-only
   DACL on Windows; failure injection leaves no partial writes.
4. Config/startup tests: backend selection and explicit opt-out behavior.

## Design

- Choose a maintained keyring/cross-platform credential crate behind optional
  platform dependencies/target cfgs (or native platform APIs) after checking
  RustSec audit impact; keep it out of server-only builds if not needed.
- Keep session metadata separate from secret storage; the credential adapter
  owns only the token bytes. Use workspace/server URL + account as the entry
  key and document collision rules.
- Preserve the existing file adapter as fallback and test double.

## Plan

- [ ] Write failing session-store tests with a fake credential store and
  fallback/migration cases.
- [ ] Add adapter(s), config/selection, migration and cleanup.
- [ ] Update `docs/operations/deployment.md`, `docs/security/security-hardening.md`,
  `docs/architecture.md` and test commands.
- [ ] Run remote/security tests, optional platform smoke, fmt/clippy/docs.

## Verification

- Fake-store/fallback/migration tests pass; legacy permissions tests remain
  green; secrets are absent from logs; real-store smoke documented and runnable
  where the platform provides it.
