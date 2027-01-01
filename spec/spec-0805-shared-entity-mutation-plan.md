# Spec 0805: Shared entity-change plan for workspace mutations

## Purpose and scope

Introduce `WorkspaceMutationPlan` in `ion-model` as the single copy-on-write
comparison result for a mutation: changed page ids, removed page ids,
page-order change and workspace metadata change. Server revision bumping and
clustered persistence scope resolution both consume this plan instead of
computing separate change views. This is the shared mutation-model foundation
requested by R31 §9.2 for subsequent scoped-persistence and conformance work.

## Evidence used

- R31 architecture recommendation: entity changes, revisions, persistence
  scope and publication currently derived separately; introduce one
  confirmable-change representation.
- Existing copy-on-write `Workspace::changes_since` and server/persistence
  baseline comparisons.

## Acceptance criteria

- **Given** before/after workspaces, **then** `WorkspaceMutationPlan::between`
  reports changed/added pages, removed pages, reorder and metadata flags.
- **Given** unchanged workspace handles, **then** the plan is empty and
  structural flag false.
- **Given** page edit-revision bumping and clustered write scope resolution,
  **then** both consume the shared plan rather than ad-hoc change collection.
- **Given** multi-page/remove/reorder changes, **then** `is_structural`
  reports true.

## Test scenarios

- `tests/failure_matrix.rs::shared_workspace_mutation_plan_reports_entity_changes_once`
- Existing clustered structural scope and page revision regressions.

## Plan and task list

1. Add `WorkspaceMutationPlan` with copy-on-write comparison and structural
   classification.
2. Replace revision baseline and clustered scope change derivation with it.
3. Run model/failure-matrix/cluster checks and commit docs.

## Verification

- Green: plan reports changed/added/removed/order/metadata and empty identity;
  revision/lifecycle tests and structural scope tests remain green.
