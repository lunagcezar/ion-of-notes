# Spec 344 - Detailed select options inside the shared option button

Extend the shared dropdown/select component so an option can include a muted
description inside the same clickable button row, with the selection check
mark and without separately selectable text. Use it for the sidebar preset
Default/Optional classification dropdown.

## Acceptance criteria

- Given a select option with a description, when the popup renders, then the
  title, description and selected check mark live inside one full-width menu
  row button.
- Given the pointer is over the description or title, when the option is
  clicked, then the option is selected, the popup closes and the trigger label
  updates.
- Given an existing select option without a description, when rendered, then
  it keeps the existing single-line shared menu row behavior.

## Test scenarios and plan

1. Add a UI test opening the sidebar preset classification select, clicking
   its description text and asserting the classification changes to Default.
2. Add `select_option_with_detail` to the shared widget helpers, delegate the
   existing `select_option` to it, and use it in the preset classification
   popup; show it in the component gallery.
3. Run UI/settings tests, formatting and documentation checks.

## Verification

- `select_option_with_detail` renders the title and optional description in
  one clickable row with the check mark inside the same button; clicking the
  description selects the option and closes the popup. Existing single-line
  `select_option` calls remain unchanged.
- `cargo test --test ui detailed_select_option_description_is_inside_the_clickable_button`
  passes; the component gallery demonstrates the detailed option.
