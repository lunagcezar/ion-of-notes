# Spec 298 — Desktop departure readiness contract

## Purpose

Move knowledge of pending edits, remote writes, catalog publication and local
durability behind one readiness interface. The fifth review identified those
conditions in the transition rendering/integration module. The existing
waiting, failure and recovery views provide the behavior to preserve.

## Acceptance criteria

- Given a close, session change or workspace operation, when the desktop
  evaluates whether saves are complete, then the transition coordinator
  receives a readiness value independent of the editor's save internals.
- Given a pending write, failure or temporarily recoverable workspace, when
  departure advances, then existing wait, retry and recovery behavior holds.

## Tests and plan

1. Enforce the readiness seam in the architecture tests.
2. Adapt persistence and editor state to readiness in one desktop module.
   Apply readiness phases and retry policy in the coordinator.
3. Run existing held-write, failed-save, catalog and viewport close integration
   regressions, then the default suite.

The spec uses existing headless UI regressions and introduces no additional
process entry point or visual changes.

The architecture check failed before extraction because the transition
integration inspected catalog state directly. The full desktop suite passed
after introducing the readiness interface.
