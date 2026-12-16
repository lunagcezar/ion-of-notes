# Spec 218 - Sidebar interactions and autoscroll

The supplied screenshots show a two-pane preset editor, separate tab rename
controls, and page row actions. Use the existing sidebar components and page
editor to implement those workflows in the desktop client.

- Given a personal layout, Library and the other shortcuts are controlled by
  the layout. Sidebar settings show the preset catalog and a preview/editor.
- Given a sidebar tab, clicking an inactive tab selects it. Clicking the
  active tab opens its actions. Rename opens an icon-and-name editor.
- Given a page in Trash, its row and the expansion marker for a parent with
  no other visible children disappear from the navigation tree.
- Given a visible page row, right-click and the ellipsis open its actions.
  The plus button creates a child and opens it in the center editor.
- Given overflow under the pointer, middle click starts autoscroll on the
  innermost eligible surface. Pointer distance controls direction and speed.
  A subsequent click, Escape, or focus loss stops it.

Test cached tree filtering, the tab menu, shared row actions, child creation,
and middle-button scrolling with Escape cancellation. This change reuses the existing page creation
transport and needs no separate deployment smoke test.

The initial tree regression reproduced the bug before the fix. The cached
sidebar now includes the trash flag when determining whether to rebuild.
