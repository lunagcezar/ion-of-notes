# Spec 246 — Share immutable payloads between persistence snapshots

## Purpose and evidence

Spec 245 measured a workspace and collaboration clone at 64.30 ms p95 for
50,000 blocks with an empty version history. The persistence coordinator
must own the exact workspace and collaboration values for each queued write.
Page content, lookup data and historical snapshot bodies can be shared until
edited, without changing queue semantics or the persisted documents.

## Acceptance and test plan

- Given a workspace snapshot, when the application edits one page, then
  the queued revision retains the original page and other pages keep sharing
  their content.
- Given a collaboration snapshot, when the application records another
  version, then the queued history is unchanged and existing serialized
  version bodies remain shared.
- Given existing workspace and collaboration JSON, then the serialized
  representation remains compatible.
- Given an opt-in run of the spec 245 workload, then it reports the same
  workspace sizes and a populated history clone workload for comparison.

Use the public model values and collaboration JSON shape for regression
tests. The existing persistence queue, failure and desktop restart tests
exercise the same store adapters and files end to end. No listener or
startup wiring changes.

## Tasks

- [x] Observe the model regression before implementation.
- [x] Share page and lookup data across workspace copies.
- [x] Share serialized history bodies across collaboration copies.
- [x] Measure the same fixtures and run the full suite.
