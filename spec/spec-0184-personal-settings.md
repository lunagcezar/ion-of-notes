# spec-184 — Personal settings

## Purpose and evidence

The eleven screenshots attached to the December 14 request show a personal
account entry in the settings rail, grouped preference and notification rows,
and a destructive confirmation dialog with an email challenge. Use these
interaction patterns with ion-of-notes typography, colors, widgets and copy.
The server remains the authority for signed-in account operations.
The three follow-up screenshots show anchored menus with the current value
marked. Clicking the trigger opens the menu without changing the value.

## Acceptance criteria

- Given an open settings window, when a person searches for a personal setting,
  then the matching account, preferences or notification section is reachable.
- Given a signed-in account, when the person opens Account, then the page shows
  their identity and sessions, and deletion requires explicit email confirmation.
  The profile photo appears in the rail and profile, with an initial as fallback.
- Given the workspace depends on its owner, when the owner attempts deletion,
  then the server refuses to orphan the workspace.
- Given a preference is supported, when the person changes it, then the app
  persists and applies it. Platform capabilities that are absent are identified.
- Given notification settings, when the person changes a supported setting,
  then it applies to the corresponding channel. Support access and connected
  apps are outside this spec.

## Test plan

- Desktop integration: search and render the three personal settings surfaces.
- Account API: profile identity, confirmation, own-session revocation, owner
  protection, avatar persistence and account deletion through the authenticated contract.
- Exercise the account route and live comment notifications over real loopback
  sockets. Use an injected queue for email tests so the gate stays offline.

## Tasks

- Extend the existing settings catalog and window.
- Wire supported controls through app commands and the existing API seam.
- Verify the desktop surfaces and account routes.

## Delivery and platform behavior

Desktop alerts request taskbar or dock attention from the running application.
The app also has an in-app banner and a button to preview it. Resend delivery
is optional and applies to direct mentions and replies. Scheduled digests,
mobile controls and desktop spelling dictionaries need separate capabilities.
