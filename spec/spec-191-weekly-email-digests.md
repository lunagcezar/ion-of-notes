# spec-191 — Weekly workspace email digest

Reuse the server's Resend credentials for an independent, account-level opt-in.
The desktop Notifications page and the browser client expose the same setting.

- Given an authenticated account and a configured email provider, when the
  member opts in, then the server schedules a digest for the next Monday at
  08:00 UTC and persists the setting across restarts.
- Given a due week, when someone else has updated pages the recipient can
  still read, then the digest reports the number of distinct updated pages.
  It contains no titles or content. An empty week sends nothing.
- Given a temporary failure or restart during delivery, when the worker retries,
  then it uses the same request and idempotency key within a 24-hour window.
  If access or the account changes, the pending delivery is discarded.
- Given an opt-out, when the worker next checks, then no new delivery is claimed.

Test authenticated opt-in, permission filtering, empty weeks, restart, stable
retries and opt-out with SQLite and a deterministic worker clock. The normal
server uses the existing network adapter. Live Resend delivery is opt-in and
requires credentials and a verified sender. Test the browser setting's assets
through the real listener.

The first test run failed because the profile field and scheduler APIs did not
exist. The summary uses the retained change feed so the email worker shares the
same activity source as synchronization.
