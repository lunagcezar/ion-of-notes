# Spec 239 - Desktop interaction and accessibility regression

Exercise the Library disclosure through the real desktop accessibility
tree and a normal-width and narrow viewport. A screen reader sees a
named expand or collapse button, its state, and its normal action.

## Acceptance criteria

- Given a collapsed Library parent, then its disclosure has an accessible
  name and reports its collapsed state.
- Given an assistive-technology activation, then the parent expands through
  the same interaction as a pointer click.
- Given a narrow or normal desktop viewport, then the interaction exposes
  the same accessible controls and visible child row.

## Verification

Use deterministic egui frames to inspect accessibility nodes and invoke
the platform action. Run the default desktop interaction suite.

The first interaction run reached the Library accessibility tree and failed
because the collapsed disclosure did not expose a name.
