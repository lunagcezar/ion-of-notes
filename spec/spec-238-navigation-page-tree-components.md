# Spec 238 - Navigation and page tree components

The sidebar tree and Library share rendering for document icons, truncated
labels, and accessible row names. Each surface retains its own actions,
indentation, and keyboard navigation.

## Acceptance criteria

- Given a custom icon or empty document, then both surfaces use the shared
  page icon rendering.
- Given a long page title, then the label remains within the row or column
  and its full accessible name stays available.
- Given an expandable page or an action menu, then each surface keeps its
  existing behavior.

## Verification

Check shared component adoption across Library and sidebar, then run the
desktop navigation and interaction tests.

The first test failed because Library and the sidebar used separate label
rendering implementations.
