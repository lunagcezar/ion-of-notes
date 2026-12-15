# spec-204 — Test delivery of notification email

Reuse the Resend worker that sends opt-in replies, mentions, and weekly
digests. Offer a test email in desktop and browser notification settings.

- Given a signed-in account and configured delivery, when the member requests
  a test email, then queue it to the address on that account. The request
  accepts no recipient, and one account can queue at most one test per minute.
- Given a queued test, when the worker receives the provider's response, then
  the settings show acceptance, rejection, or an unconfirmed outcome.
  Acceptance does not assert arrival in the inbox.
- Given a local unsigned session or a server without an email provider, when
  a test is requested, then return a structured error and queue nothing.
- Given either shipped Compose stack, when the optional email configuration is
  included, then the sender and file-based secret reach the server container.

Test the account route and worker result with the injected queue. Exercise the
authenticated HTTP route and embedded UI through the real listener without
external delivery. Sending live requires an operator-supplied Resend key and
sender. The Compose override can be checked with `docker compose config`.
