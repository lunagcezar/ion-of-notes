# Spec 585 — Browser real-time collaboration

## Scope and evidence

The audit found the browser UI at `/app` used REST only and did not implement
the WebSocket transport, so remote edits were invisible until manual reload.
This spec wires the browser to the existing change-feed and presence protocol
using single-use real-time tickets and conflict-safe REST block saves.

## Acceptance and tests

- Given a signed-in browser session, when the workspace opens, then it requests
  a single-use real-time ticket and connects to
  `/ws/workspace/{id}?ticket=...&since=...` over `ws:`/`wss:` derived from the
  configured server URL.
- Given a `ready` message, then the browser tracks the sequence cursor; when a
  `reset_required` flag is present it refreshes pages and the current page.
- Given a `change` message for the open page with no dirty local block, then the
  page reloads from the REST snapshot; if local blocks are dirty, the reload is
  deferred until saves finish rather than overwriting mid-edit text.
- Given a change for another page, then the page list refreshes.
- Given `presence` messages, then the active member names render in the
  `presence` status element.
- Given a save, then the browser re-fetches the page and refuses to overwrite a
  block whose remote text changed since the loaded snapshot, reporting the
  conflict and keeping the local text visible.
- Given a closed socket or unavailable server, then the browser reconnects with
  bounded exponential backoff and sends periodic pings while connected.
- Given sign-out, then the socket, timers, dirty set and presence clear.

## Plan

Extend `app.html` with realtime status/presence elements, add ticket-based
WebSocket lifecycle, reconnect/ping, message handling, dirty-block tracking
and conflict-safe saves to `app.js`, and extend the browser web contract test.
