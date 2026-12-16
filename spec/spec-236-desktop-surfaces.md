# Spec 236 - Shared desktop surfaces

Dialog and popover components own frame styles, viewport-constrained form
widths, and the common pointer dismissal rule. Submenus with their own
anchor or click region retain their explicit dismissal policy.

## Acceptance criteria

- Given a form dialog on a narrow window, then it uses the shared viewport
  constraint.
- Given a click outside an ordinary floating surface, then it dismisses
  through the same pointer predicate as the other ordinary floating surfaces.

## Verification

Check the shared surface module and run the default desktop interaction
suite, including modal and popup dismissal.

The first test failed because the reviewed dialogs set their own width
and repeated pointer dismissal checks.
