# Spec 568 — Desktop startup destinations

## Scope and evidence

The supplied preferences screenshots show a startup policy separate from the
default destination. Use the existing ion-of-notes controls and navigation.

## Acceptance and tests

- Given session restoration and saved tabs, when launching, then eligible
  tabs reopen in order with the previously focused tab selected.
- Given default-page startup, missing tabs, or a workspace switch, when opening
  the workspace, then use its selected default destination.
- Given new-tab search disabled, when adding a tab, then open last visited,
  the first sidebar page, Library, or the assistant as configured.
- Given a legacy preferences file, when loading, then retain its startup and
  destination semantics as far as possible.

Test workspace-scoped tab restoration, missing pages, active selection and
default destinations through the desktop navigation policy. Use the shipped
native screenshot harness for desktop settings where available.

## Verification

`cargo test --locked --test desktop_preferences` initially reported the
missing landing policy. The Windows tests passed for the four destinations
and restoration with a missing tab ahead of the selected page.
