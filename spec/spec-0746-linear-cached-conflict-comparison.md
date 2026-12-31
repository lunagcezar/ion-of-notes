# Spec 0746: Linear cached E2EE conflict comparison

## Purpose and scope

Close R25-06: the shared encrypted conflict comparison searched the remote
block list for every local block and vice versa, giving O(n*m) comparisons,
and rebuilt all strings on every graphical/accessibility projection. The
comparison now indexes blocks by id for linear work, caches the shared
projection by page/revision/edit generation, returns a shared `Rc`, and
invalidates on edits, remote reloads, page switches, conflict resolution and
lock/reset so decrypted comparison content is not retained past its relevance.

## Evidence used

- R25-06 static inspection: nested `.find()` loops in conflict comparison and
  repeated string construction while comparison remains open.
- Specs 0738 and 0743 shared conflict projection and pending intent lifecycle.

## Acceptance criteria

- **Given** local and remote pages, **then** changed blocks are computed with
  id indexes in average linear time while preserving local order followed by
  remote-only blocks.
- **Given** unchanged local/remote page state and compare open, **then** the
  graphical preview and AccessKit projection reuse one cached comparison.
- **Given** local edits, remote reload/save/conflict merge, page switches,
  closing comparison, reload confirmation or workspace lock, **then** the
  cached decrypted comparison is invalidated.
- **Given** the accessible conflict test, **then** both titles and comparison
  content remain exposed.

## Test scenarios

- `tests/remote.rs`:
  `encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  exercises shared graphical/AccessKit comparison through conflict resolution.
- Existing accessibility/E2EE editor tests.

## Plan and task list

1. Replace nested block searches with id-indexed linear comparison preserving
   output order.
2. Cache `Rc<ConflictComparison>` keyed by selected page, edit generation and
   remote revision; invalidate explicitly on content/page/conflict/lock changes.
3. Run desktop remote/accessibility tests; update docs/changelog/index.

## Verification

- Green: encrypted conflict regression passes with shared cached comparison
  and explicit invalidation; full desktop test gate run before release.
