# Spec 570 — Native client launcher

## Scope and evidence

The supplied tray menu and floating views demonstrate desktop entry points
for the existing workspace search and assistant. Reuse their renderers and
state. Provide independent controls with ion-of-notes styling.

## Acceptance and tests

- Given quick search enabled, when clicking the client tray icon or using the
  assistant shortcut, then open the floating assistant.
- Given quick search disabled, when clicking the client tray icon, then
  activate the main window.
- Given an enabled search shortcut, when invoking it from another window,
  then show existing search with its filters. Open selected pages in the main
  window. Escape dismisses the launcher.
- Given login startup enabled, when logging in, then respect the foreground
  or background launch preference. Quit uses the existing save-aware close.

Test action routing and preferences. Exercise the tray and global shortcuts on
each available host. Document desktop-environment support.

Windows uses native hotkey registration. X11 uses its global key grabs.
Wayland uses the GlobalShortcuts portal, which requires a compositor portal
backend supporting that interface. Linux trays require a StatusNotifierItem
host. If the tray cannot initialize, login startup leaves the workspace
visible. A desktop process must be running to receive shortcuts.

## Verification

`cargo check --locked --bin ion-of-notes` passed on x86-64 Linux in WSL,
including the Wayland portal adapter. Interactive shortcut activation
and OS login require verification in supported graphical sessions.

The Windows Preferences screenshot initially exposed a reentrant egui
context access in the shortcut fields. Reading the focus state before
mutating the draft storage resolved the hang. Native captures of
Preferences and the shared assistant then completed.
