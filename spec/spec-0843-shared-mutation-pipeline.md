# Spec 0843: Consolidate shared page mutation admission pipeline

## Purpose and scope

Consolidate page-candidate integrity validation and server-owned revision
normalization in one `server::mutation` pipeline used by create, PATCH, move and
duplicate before response/outcome construction and persistence, eliminating
divergent per-handler rules.

## Evidence used

- R33 architecture analysis: handlers normalized revisions/responses at
  different stages, causing R33-01/R33-02/R33-04.
- Existing `WorkspaceIntegrity` and `WorkspaceMutationPlan` components.

## Acceptance criteria

- **Given** any page create/update/move/duplicate, **then** the candidate is
  normalized using persisted baseline or tombstone policy and validated before
  response preparation.
- **Given** a no-op or real content PATCH, **then** response revision equals
  persisted state.
- **Given** create/move/duplicate paths, **then** returned DTO and subsequent
  GET agree.

## Test scenarios

- `tests/client.rs::shared_mutation_pipeline_normalizes_create_move_update_and_duplicate`
- Existing 0839–0842 regression tests.

## Plan and task list

1. Add shared mutation preparation module and server entry point.
2. Route create/update/move/duplicate through it; reuse normalization in commit
   revision bump.
3. Verify and commit.

## Verification

- New pipeline regression passed: create 0, move 1, no-op preserves, edit
  increments, duplicate 0, all responses equal GET.
- Existing structural and normalized-response tests remain green.
