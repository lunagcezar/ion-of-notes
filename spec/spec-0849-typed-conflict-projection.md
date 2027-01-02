# Spec 0849: Typed conflict projection and copy-resolution capability

## Purpose and scope

Close R33-10. Add `ConflictTarget` and `WorkspaceConflict::comparison_values`
in `ion-model` so conflict UI/accessibility show field-accurate local/remote
values for all page fields, parents, blocks, properties, workspace settings,
orders and collections. Add `ConflictPolicy::save_as_copy_supported` and gate
Save-as-copy UI/accessibility/resolution to page conflicts with a local draft
page.

## Evidence used

- R33 static finding: `conflict_values` fell back to page titles for icon,
  parent, cover, appearance and showed unchanged for settings/collections;
  Save-as-copy was offered for non-page conflicts.
- Typed model conflicts from specs 0825/0848.

## Acceptance criteria

- **Given** icon/parent/title/block/property/settings/order/collection
  conflicts, **then** comparison values come from the typed target and show the
  correct field/entity values.
- **Given** workspace/settings/order/collection-only conflicts, **then**
  SaveAsCopy is disabled/rejected.
- **Given** page field conflicts with local page, **then** SaveAsCopy remains
  available.

## Test scenarios

- `tests/model.rs::typed_conflict_projection_reports_field_specific_values_and_copy_capability`
- Existing conventional conflict panel/accessibility UI tests.

## Plan and task list

1. Add `ConflictTarget` parsing and `comparison_values` projection in model.
2. Use shared projection in conflict panel and AccessKit; gate SaveAsCopy
   capability in UI, accessibility and resolver.
3. Verify model/UI tests and commit.

## Verification

- Model projection test passed for icon, title, parent, settings, collection
  target and save-copy capability; UI panel regression remained green.
