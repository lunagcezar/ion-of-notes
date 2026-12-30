# Spec 0727: Anchor-preserving bounded text diff fallback

## Purpose and scope

Close R23-04: when a REST text change exceeded the 256-edit Myers budget, the
fallback replaced the whole changed interval and removed unchanged internal
substrings, moving concurrent offline CRDT edits. Keep the bounded Myers trace
and add a hierarchical fallback that trims common edges, finds the longest
unchanged internal anchor, recursively diffs around it and replaces only
unmatched regions.

## Evidence used

- R23-04 reproduction: distance 256 preserved the offline edit 10/10; distance
  257 failed 10/10.
- Spec 0714 bounded Myers memory work.

## Acceptance criteria

- **Given** old `Overview` and a new string with a 128-char prefix and 129-char
  suffix (distance 257), **then** the diff inserts prefix/suffix while
  preserving `Overview` unchanged.
- **Given** a concurrent offline insertion inside `Overview`, **then** the CRDT
  reseed result keeps that insertion between the new prefix and suffix.
- **Given** Unicode and multi-segment inputs, **then** applying the edits
  reconstructs the target exactly.
- **Given** the large Unicode replacement benchmark, **then** the bounded
  memory behavior remains intact.

## Test scenarios

- `tests/model.rs`:
  `text_diff_preserves_anchor_across_edit_distance_boundary`
  and existing large-Unicode bounded-memory test.
- `tests/crdt.rs`:
  `rest_snapshot_reseed_preserves_offline_middle_edit_past_myers_budget`

## Plan and task list

1. Add distance 255/256/257 and Unicode boundary tests.
2. Implement suffix-automaton longest-common-substring fallback with recursive
   anchor splitting and bounded anchor/depth budgets.
3. Add the CRDT concurrent-offline regression beyond the Myers budget.
4. Run model/CRDT suites and the memory-capped test; update docs.

## Verification

- Boundary model tests and the CRDT distance-257 test pass; existing large
  Unicode replacement output remains a single bounded replacement.
