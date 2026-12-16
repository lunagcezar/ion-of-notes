# Spec 272 — Expand desktop visual and accessibility regression coverage

## Purpose and evidence

The third review found that the desktop matrix primarily asserted the
Share action. The project UI guidelines also cover sidebar labels, editor
alignment, settings controls and menus.

## Acceptance criteria

- Given normal and scaled desktop layouts in supported locales, then
  the sidebar, editor and page action menu keep essential labels visible.
- Given keyboard navigation or assistive activation, then the settings
  rail exposes named destinations and the active tab.
- Given a developer opts into native captures, then the matrix includes
  additional settings surfaces and the debug component gallery.

## Test scenarios

Render production frames in English, Portuguese and Esperanto. Inspect
clipping of selected labels, open the page menu and activate a settings
tab with AccessKit. The native screenshot matrix remains opt-in because
it requires the desktop renderer and a usable display.

## Plan

- [x] Observe missing assistive names in settings navigation.
- [x] Expose the settings tab role and selected state.
- [x] Test additional production surfaces and expand optional captures.
- [x] Run the full Cargo suite.

The matrix initially found no accessible name on the page menu trigger.
The named trigger, settings tab semantics and label clipping checks
passed in all three locales, along with the full Cargo suite. The native
matrix remains opt-in.
