# Spec 310 — First-run connection choice

Offer a permanent local workspace, a temporary anonymous workspace, or
sign-in to a self-hosted server on a fresh profile. Use the existing server
settings for URL and credentials. Keep existing profiles and scripted startup
working. A remembered server session can resume on ordinary startup.

Given a new profile, when the welcome screen opens, then it shows all
three choices before creating local workspace files. Selecting anonymous use
opens the editor in memory. Selecting local storage opens and persists the
local workspace in the current process. Selecting the server opens the
existing login form. Returning from that form before choosing a successful
connection restores the welcome screen.

Drive the real native frame in a new profile and assert the welcome
choices, click-through and filesystem effects.

Status note (2026-12-18): the self-hosted choice now continues through the
server address and credentials popups (spec-321) instead of opening Settings
Server directly. The rest of this spec remains current.
