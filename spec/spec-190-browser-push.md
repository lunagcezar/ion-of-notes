# spec-190 — Browser push while the workspace is closed

Use the existing self-hosted browser client and the Web Push, Notifications
and Service Worker APIs. The desktop's taskbar attention remains available
while the desktop client is running.

- Given an authenticated browser and a configured server, when the user
  enables push, then the same-origin client records a subscription associated
  with its session. Revoking the session stops future sends.
- Given a subscribed member is mentioned or receives a reply on a readable
  page, when the workspace tab is closed, then the service worker can show
  a generic notification. The message contains neither page content nor
  an account credential.
- Given an arbitrary URL or expired subscription, the server rejects the
  registration or retires endpoints that the push service marks gone.

Test the account API and delivery queue without an external push service.
Smoke-test the worker and manifest through the real HTTP listener.
Live delivery requires a configured VAPID identity and supported browser.
