# Spec 234 - Design token compliance

Use shared spacing constants, component sizes and themed error colors in
the reviewed desktop surfaces.

## Acceptance criteria

- Given the reviewed sidebar, library, and settings controls, then spacing
  and popover or dialog sizing use named tokens.
- Given a sharing or chrome error in either theme, then its color comes
  from the palette.

## Verification

Check the reviewed call sites and run the default desktop test suite.

The token test initially failed on the inline Library spacing.
