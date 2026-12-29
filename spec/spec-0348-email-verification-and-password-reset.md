# Spec 348 - Email verification and self-service password reset

Add self-service account security using single-use email tokens: verify an
account's email address and let a signed-out member reset a forgotten password
when the server has an email transport (spec 347). Registration remains
invite-first; the owner-driven reset stays available as an administrative
fallback.

## Purpose and scope

- Persist account email verification state and single-use token records
  (hashed token, purpose, account/email binding, expiry, consumed time).
- Endpoints for requesting a password reset, validating/consuming a reset
  token and setting a new password, plus verifying an email address.
- Anti-enumeration responses, rate limiting, token expiry/cleanup and session
  revocation after a successful password reset.
- Email links built from a configured public server URL; no passwords or
  secrets in URLs or logs.
- Desktop and browser `/app` surfaces for "forgot password", reset and
  verification status as appropriate.
- Out of scope: two-factor authentication, OAuth/social login, changing an
  account's email address, open self-registration, SMS delivery.

## Evidence

- `docs/review-response.md` lists email verification/self-service reset as
  deferred; registration is invite-first (`POST /api/v2/auth/register`) and
  `POST /api/v2/auth/reset` is owner-only.
- `src/auth.rs` and `src/store/*` own accounts, Argon2id password hashing,
  sessions and auth persistence.
- Spec 347 provides the shared email transport; Resend/SMTP must not be
  coupled into the account use cases.
- Existing auth routes and privacy rules are in `src/server/routes/policy.rs`,
  `src/server/services/auth.rs` and `docs/security/authorization.md`.

## Acceptance criteria

- Given an invited member registers with a valid invite token, when the
  account is created, then its email verification state starts as unverified
  and a verification token can be issued and delivered through the email
  transport.
- Given a valid unexpired verification token, when the user opens the
  verification link/endpoint, then the account is marked verified, the token is
  consumed and a second use is rejected.
- Given an unknown email, a known-but-unverified email or an unconfigured email
  transport, when a password-reset request is made, then the public response is
  the same non-enumerating acknowledgement (with rate limiting and no token
  leaked), while a known email with delivery configured receives a reset link.
- Given a valid unexpired reset token, when the user submits a new password
  meeting the password policy, then the password hash is replaced atomically,
  the token is consumed, all existing sessions for that account are revoked and
  the user can sign in with the new password.
- Given an expired, already used, malformed or cross-account token, when it is
  submitted, then the request is rejected with the documented auth error and no
  account/password state changes.
- Given repeated reset or verification requests for one address/client, when
  the rate/cooldown bound is reached, then the service returns the existing
  throttled response without sending more mail.
- Given a reset/verification request, when the email is rendered, then it
  contains the configured public URL and no password, session token or secret;
  user-supplied values are escaped and header-injection safe.
- Given a reset completes, when audit/account events are recorded, then the
  event never contains the plaintext token or password; token records are not
  exposed through any API.
- Given the server restart, when pending tokens are validated, then issued
  tokens remain valid until expiry when their store persists them, and
  expired/consumed tokens are pruned.

## Test scenarios (written before implementation)

1. `tests/auth.rs` / `tests/security.rs`: invite registration, verification
   issue/consume/reuse/expiry, reset request for unknown/known emails, rate
   limits, password policy rejection, password reset revokes sessions and allows
   the new password.
2. `tests/sqlite_store.rs` and shared store tests: token persistence,
   single-use atomic consume, expiry cleanup, restart round trip, JSON/SQLite
   (and PostgreSQL where enabled) parity.
3. `tests/web.rs`: endpoints, status codes, envelope/request IDs, non-
   enumeration, rate-limit headers and authorization route policies.
4. `tests/i18n.rs`/UI tests: desktop and `/app` messages for forgot/reset/
   verification states in all locales; no secrets in logs.
5. Regression: owner-initiated `POST /api/v2/auth/reset` remains authorized and
   behaves as before.

## Design

- Add token storage beside accounts/sessions in the auth store ports and
  adapters; tokens are random opaque values stored hashed with a purpose and
  expiry.
- Keep token issuance/consumption in an auth service/usecase, not in route
  handlers; reuse the shared rate limiter and email queue.
- Use one-time links that require an explicit user action (POST to complete
  reset/verification); do not perform state changes on bare GET prefetch.
- Add a configured public base URL for links; refuse to send actionable links
  when it is missing/insecure.
- Update `docs/api-contract.md`, `docs/data-model.md`,
  `docs/security/authorization.md`, `docs/requirements.md` and `.env.example` for the
  new routes/config.

## Plan

- [ ] Write failing tests for token model/store, endpoints, anti-enumeration,
  session revocation and rate limits.
- [ ] Extend auth model/ports/adapters with verification state and one-time
  tokens; add migrations to every store adapter.
- [ ] Implement use cases, routes and route policies; wire links to spec 347.
- [ ] Add desktop/browser UI entry points and localized copy.
- [ ] Update docs, data model and API contract; run full core + relevant UI
  gates.

## Verification

- Auth/security/web/store test suites cover every acceptance criterion,
  including reuse, expiry, enumeration parity and session revocation.
- Token tests prove atomic single consumption and restart persistence.
- Full core tests, server/web tests, formatting, clippy and documentation
  checks pass.
