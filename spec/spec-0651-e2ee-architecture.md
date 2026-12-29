# Spec 0651 — E2EE architecture decision and legacy retirement

## Purpose and evidence

R19 found overlapping E2EE paths and unclear ownership between workspace-key
pages, the legacy vault, legacy attachments/sync logs and MLS shared
snapshots. The product allows abandoning unpublished legacy formats.

## Scope

Record the definitive E2EE model, explicit workspace modes, page snapshot
model, device/group lifecycle, recovery contract pointer and crate direction
in ADR-030. No wire behavior changes in this spec.

## Acceptance criteria

- Given a reader of the architecture docs, then ADR-030 states the two
  workspace modes, snapshot content model, retired legacy paths, device/group
  lifecycle and recovery dependency.
- The specification index, changelog, requirements and R19 disposition link
  the decision.

## Test scenarios

Documentation drift gate (`tests/docs.rs`) accepts all links and spec index
entries.

## Verification

`cargo test --locked --test docs` passed; ADR and spec links validated.
