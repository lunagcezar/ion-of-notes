# Spec 517 - Exhaustive borrowed storage serialization equivalence coverage

## Purpose and scope

Address the maintenance risk noted in the fifteenth review: `StoredBlockJson`
borrows and mirrors `BlockData` fields, so future model fields must stay
byte-identical to ordinary model JSON serialization for rolling comparisons.

## Acceptance criteria

- Regression builds blocks for `BlockKind::all()` plus Heading4, TableRow,
  Toggle, ChildPage, ColumnList, Column, Image and Unsupported.
- Every optional and nested field is populated: custom object, mixed rich-text
  variants (text, link, equation, mention with non-default annotations),
  checked/collapsed, parent, created/edited time/by, trash, unsupported type,
  table width/headers/cells, child page title, image asset/crop/width, colors,
  reactions and nested children.
- Persisting snapshots and reading `workspace_blocks.json` compares each
  stored row byte-for-byte with `serde_json::to_string` of the model block
  with children cleared.
- Reloading via `load_workspace()` round-trips the complete page including
  nested children.

## Tests

`tests/multi_node_postgres.rs::postgres_borrowed_block_projection_matches_model_serialization_for_all_fields`.

## Implementation

- Test-only addition; production `StoredBlockJson` remains unchanged and is
  now guarded for field/attribute drift.

## Verification

Targeted PostgreSQL regression passed.

## Residual limitations

- New model fields still require adding them to both `BlockData` and
  `StoredBlockJson`; the test catches omitted serialization for any field set
  by the fixture. Physical Android verification remains out of scope.
