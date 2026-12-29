# Spec 573 — Background launcher viewports

## Scope and evidence

On Windows, the registered login command left the workspace window hidden.
Invoking command search in that state caused egui to panic before creating
the immediate child viewport. With the workspace visible, both native panels
opened with a dark gap around an inner dialog and the assistant had two title
bars. Windows also reported that both default key combinations were in use.

## Acceptance and tests

- Given login startup in the background, when a registered hotkey opens a
  panel, then the panel appears and the workspace stays hidden.
- Given a native search or assistant panel, when the OS paints its viewport,
  then the surface fills the client area and uses the native title bar.
- Given an available alternate shortcut, when it is configured, then it
  opens the intended panel. An occupied combination reports the conflict.
- Given a closed or replaced launcher, when its old viewport reports input,
  then the workspace ignores results from that viewport.

Re-run the Windows startup command with an isolated workspace and use a
second process to press both registered shortcuts. Exercise workspace
search, filtering and dismissal. Repeat in the isolated Linux desktop.

## Plan

Use eframe's deferred viewport lifecycle for the OS windows. Publish a
render snapshot and return input through the active viewport's channel,
then apply commands through the existing desktop handlers.
