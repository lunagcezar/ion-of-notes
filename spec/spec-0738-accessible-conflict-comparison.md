# Spec 0738: Accessible encrypted conflict comparison content

## Purpose and scope

Close R24-08: the accessible encrypted conflict comparison exposed only the
labels "Local draft" and "Remote version" without the titles or block contents
of either version, so a screen-reader user could not compare them. A shared
conflict comparison projection now feeds both the graphical preview and the
AccessKit tree with both titles, block contents and changed-block differences.

## Evidence used

- R24-08 reproduction: AccessKit contained Local draft and Remote version but
  not the remote title while the graphical preview showed both.
- Specs 0688, 0709, 0725 and 0730 encrypted accessibility and conflict actions.

## Acceptance criteria

- **Given** an encrypted conflict with Compare versions open, **then** the
  shared projection contains local/remote titles, local/remote block contents
  and changed-block differences.
- **Given** the accessible tree is built while comparison is open, **then** it
  exposes both version labels, both titles and all non-empty block contents.
- **Given** the graphical preview is rendered, **then** it uses the same
  comparison projection.
- **Given** comparison is closed or no conflict exists, **then** no comparison
  content is projected.

## Test scenarios

- `tests/remote.rs`:
  `encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  asserts AccessKit exposes both version labels, the local draft title and the
  remote title.

## Plan and task list

1. Extend the red encrypted conflict regression to inspect accessible text.
2. Add `ConflictComparison` and changed-block differences to the editor
   projection; feed both the graphical preview and AccessKit nodes.
3. Run desktop remote/accessibility tests; update docs/changelog/index.

## Verification

- Red: AccessKit text contained both labels but not "Remote title".
- Green: desktop conflict regression passes with both titles and version
  contents exposed in the accessibility tree.
