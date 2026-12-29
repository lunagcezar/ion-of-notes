# spec-161 - Sidebar invite card spacing and non-selectable labels

- Status: implemented (2026-11-30)
- Related: `spec-013`, `spec-057`, `spec-159`

## Purpose and scope

Two small sidebar regressions remained after the content-sized invite card:

1. the card touched the workspace switcher below it because the bottom-up
   layout had no space between the account row and the card;
2. the card's two labels were selectable, so dragging over the button selected
   text instead of feeling like a button.

## Acceptance criteria

A1. **Given** the sidebar bottom group, **when** the invite card renders, **then**
there is an `SPACE_8` gap between the card and the workspace switcher below it.

A2. **Given** the invite card, **when** the pointer drags over its labels,
**then** no text selection starts and the card remains one click target.

A3. **Given** the card, **when** it is hovered or clicked, **then** the existing
hover outline and Share command still work.

## Test scenarios

- `tests/ui.rs`: a source policy test asserts the card is preceded by
  `ui.add_space(SPACE_8)` and both labels use `.selectable(false)`.
- Screenshot `selection-text`: the bottom group shows the gap.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- In the bottom-up layout, space must be added **before** the card to appear
  between the account row and the card; the existing post-card space stays for
  the customize row. The leading value is `SIDEBAR_INVITE_GAP` because the
  frame's bottom margin is added below the layout cursor; the measured visual
  gaps are 12 px below and 11 px above (one pixel of layout rounding).
- Replace `ui.label(...)` with
  `ui.add(egui::Label::new(...).selectable(false))` for both card lines.

## Plan / tasks

- [x] Add the source policy test and this spec.
- [x] Add the pre-card gap.
- [x] Disable label selection.
- [x] Capture the sidebar screenshot and run the gate.
