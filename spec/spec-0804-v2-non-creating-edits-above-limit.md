# Spec 0804: Allow non-creating V2 edits above the block limit

## Purpose and scope

Close R31-10. The V2 block limit check now only rejects a mutation when it
actually creates at least one block (`additional > 0`) and would cross the Free
multi-member lifetime limit. Workspaces already at or over 1000 blocks can
update titles, favourite flags, existing block text, remove blocks and perform
other non-creating edits through V2; creating pages/blocks beyond the limit
remains restricted, matching the documented API contract.

## Evidence used

- R31-10: `RequestBudget::block_limit_reached` evaluated
  `blocks + 0 > 1000`, rejecting a V2 title PATCH with 403 while V1 succeeded
  and while additional block count was zero.
- `src/server/limits.rs`, `src/server/routes/pipeline.rs`, `docs/api-contract.md`.

## Acceptance criteria

- **Given** workspace block counts 999, 1000 and 1001, **then** title,
  favourite and existing-text page PATCHes and block removal succeed through
  V2.
- **Given** 999 blocks, **then** the write that reaches 1000 blocks succeeds.
- **Given** 1000 or 1001 blocks, **then** creating a page/block that would add
  content beyond the limit still returns 403 `restricted_resource`.
- **Given** no block addition, **then** the pipeline performs no blocked-write
  charge or rejection.

## Test scenarios

- `tests/limits.rs::edits_without_new_blocks_work_above_the_free_block_limit`
- Existing `the_write_that_reaches_the_block_limit_succeeds` and paid-plan tests.

## Plan and task list

1. Add red matrix test for 999/1000/1001 blocks with title/favourite/text/remove
   edits and page creation boundary.
2. Short-circuit block-limit rejection when additional block count is zero;
   keep boundary behavior for positive additions.
3. Run limits tests and commit docs.

## Verification

- Red observed: V2 title PATCH at 1001 blocks returned 403.
- Green: all non-creating edits succeed at 999/1000/1001, page creation
  succeeds at 999 and is rejected at 1000/1001.
