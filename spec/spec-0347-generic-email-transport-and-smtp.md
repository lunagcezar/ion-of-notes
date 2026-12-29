# Spec 347 - Generic email transport port and authenticated SMTP delivery

Introduce a transport-neutral email seam, move the existing Resend delivery
behind it and add an optional authenticated SMTP submission adapter so
self-hosted operators can use an existing relay (Postfix, Mailcow, SES SMTP,
Postmark, Resend SMTP). Keep queueing, retry policy, consent checks, template
rendering and digest scheduling above the transport; they must not depend on
which provider sends the message.

## Purpose and scope

- Define an `EmailTransport` port (request envelope in, provider outcome out)
  with a stable message id and idempotency metadata where the provider supports
  it.
- Keep the current Resend HTTPS adapter as the default provider.
- Add an explicit authenticated SMTP submission adapter (port 587 STARTTLS or
  port 465 implicit TLS) with certificate validation, timeouts, size/header
  limits and credentials from environment variables or mounted secret files.
- Route the existing notification/test-email worker and all message kinds
  through the port.
- Out of scope: direct-to-MX delivery on port 25, unauthenticated open relays,
  provider-specific webhook callbacks for bounce/complaint handling, email
  verification and password-reset flows (spec 348).

## Evidence

- `src/server/email_notifications.rs` sends notifications and test mail through
  Resend HTTPS with an in-memory bounded queue.
- `docs/research/research-spellcheck-and-email.md` records: keep Resend as the first
  provider, add authenticated SMTP if operators need provider choice, reuse
  the same server-side sending interface.
- `docs/operations/deployment.md` documents `RESEND_API_KEY`, `RESEND_API_KEY_FILE` and
  `ION_OF_NOTES_EMAIL_FROM`.
- The project keeps dependencies small and enforces RustSec audit checks, so a
  new mail dependency must be optional and reviewed.

## Acceptance criteria

- Given the email configuration is absent, when the server starts, then email
  delivery stays disabled and existing behavior is unchanged.
- Given `ION_OF_NOTES_EMAIL_PROVIDER=resend` with the existing Resend
  credentials, when a notification or test email is queued, then delivery uses
  the Resend HTTPS adapter with the same request semantics as before, including
  its idempotency key handling.
- Given `ION_OF_NOTES_EMAIL_PROVIDER=smtp`, the SMTP host/port, sender and
  credentials (inline or `_FILE` secret), when a message is sent, then the
  adapter connects with TLS (STARTTLS required by default, implicit TLS for
  465), validates the server certificate and sends the rendered message.
- Given SMTP configuration with an insecure plaintext option, when it is not
  explicitly enabled for development, then plaintext submission is refused.
- Given a recipient, subject or body with CR/LF or header injection attempts,
  when a message is built, then headers are rejected or folded safely and no
  extra recipient/header is emitted.
- Given a provider timeout, connection failure or non-accepting response, when
  delivery is attempted, then a bounded, classified outcome is recorded, the
  durable job retry rules apply, and secrets/body text never appear in logs.
- Given a message larger than the configured cap, when it is queued, then it is
  rejected before opening a provider connection.
- Given a provider accepts a message, when an SMTP provider does not return an
  idempotency mechanism, then the job layer uses a stable `Message-ID` and does
  not blindly retry an ambiguous outcome beyond the documented policy.
- Given the email provider can send test mail, when the signed-in user runs
  the existing "Send test email" action, then it uses the configured transport
  and reports accepted/rejected/unconfirmed as today.
- Given a transport implementation is needed in tests, then a fake transport
  can be injected without a listener or network access.

## Test scenarios (written before implementation)

1. `tests/web.rs` or a new `tests/email.rs`: configuration parsing for disabled,
   Resend and SMTP providers, `_FILE` secrets, invalid combinations and
   startup refusal of plaintext SMTP unless explicitly allowed.
2. Unit/integration tests for the transport port: fake transport accepts,
   rejects and times out; verify existing notification/consent checks still run
   before transport delivery; verify test-email status transitions.
3. SMTP adapter tests against an in-process loopback SMTP server (or test
   harness): STARTTLS required, certificate validation, implicit TLS, auth
   mechanism selection, header-injection rejection, size cap, timeout and
   cleanup of temporary state.
4. Resend adapter regression tests: existing request shape, idempotency key and
   error mapping remain unchanged behind the port.
5. Cargo dependency/audit check for the optional SMTP crate and server-only
   build without the `desktop` feature.

## Design

- Keep the port in the application/server layer and put adapters under
  `src/server/` beside the existing Resend sender; no provider type leaks into
  `model`.
- Configuration is explicit (`ION_OF_NOTES_EMAIL_PROVIDER=resend|smtp`); do not
  guess a provider from whichever secret happens to be present.
- Durable jobs, retries, consent rechecks and digest scheduling remain shared;
  the transport only sends one fully built envelope.
- Prefer a maintained SMTP client crate behind an optional feature over a
  hand-written protocol parser. Document the dependency and RustSec status.
- Test SMTP with a local fake server; provide an opt-in container smoke
  (Mailpit or similar) documented in `docs/operations/deployment.md`.

## Plan

- [ ] Add failing tests for configuration, transport outcomes, header safety
  and SMTP connection requirements.
- [ ] Introduce the email transport port and adapt the Resend path to it.
- [ ] Add the optional SMTP adapter and explicit configuration/secrets.
- [ ] Update `docs/operations/deployment.md`, `docs/security/security-hardening.md`,
  `docs/requirements.md` and `.env.example`/Compose examples for SMTP.
- [ ] Run core tests, server/web tests, fmt, clippy and documentation checks.

## Verification

- Email tests cover disabled, Resend and SMTP providers, secret files, SMTP
  TLS/auth/timeout/header safety and fake-transport injection.
- Existing Resend notification and test-email tests remain green.
- `cargo test --no-default-features --test web` (or the new email test target),
  formatting, clippy and documentation checks pass; the SMTP dependency is
  optional and includes no known advisory exception.
