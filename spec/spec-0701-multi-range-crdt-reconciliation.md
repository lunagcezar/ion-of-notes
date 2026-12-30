# Spec 0701: Multi-range REST to CRDT text reconciliation

## Purpose and scope

Close R21-05: REST snapshot reseeds used one contiguous character edit, so a
change at both ends of a text could delete and reinsert the unchanged middle.
A concurrent offline insertion in that middle then moved to the start. Add a
minimal multi-range character diff and apply its edits from the end backwards
to the Yrs document, preserving every unchanged substring and its CRDT item
identity.

## Evidence used

- R21-05 reproduction: original `Overview`, offline `Over local view`, REST
  `Server Overview end` produced ` local Server Overview end` in 10/10 runs
  instead of `Server Over local view end`.
- Spec 0696 single-edit snapshot reseed regression.

## Acceptance criteria

- **Given** server text `Overview`, **when** a client inserts ` local ` after
  `Over` offline and a REST update changes the page to `Server Overview end`,
  **then** applying the offline update yields `Server Over local view end` on
  the server and synced client.
- **Given** any old/new text pair, **when** `TextEdit::diff_between` is applied,
  **then** it reconstructs the new text, preserves unchanged middle runs, and
  handles Unicode character offsets correctly.
- **Given** existing comment-anchor `TextEdit::between` behavior, **then** it
  remains unchanged for single-range anchor rebasing.

## Test scenarios

- `tests/crdt.rs`:
  `rest_snapshot_reseed_preserves_offline_middle_edit_across_both_ends`
- `tests/model.rs`: `text_diff_preserves_common_segments_and_unicode`

## Plan and task list

1. Add the red CRDT test for an offline middle insertion plus REST changes at
   both ends.
2. Implement Myers shortest-edit diffing in `ion-model`, preserving common
   segments and Unicode char offsets.
3. Apply multi-range edits in reverse order during server snapshot reseeds.
4. Run CRDT/model suites and update docs, changelog and spec index.

## Verification

- Red: observed ` local Server Overview end`.
- Green: observed `Server Over local view end`; both snapshot reseed tests and
  the Unicode/multi-segment model test pass.
