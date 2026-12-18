# Spec 281 — Extract transition coordination from its presentation

## Purpose and evidence

Review finding R4-10 and section 6.2 identified that `shutdown.rs` combined
departure state, workspace-operation progress, recovery choices and egui
rendering in one module. The shared transition flow is valuable, but its rules
should be separable from the presentation so recovery screens can change
without editing transition decisions.

## Acceptance criteria

- Given transition state and coordination rules, then they live in
  `src/ui/transition/state.rs` and `coordinator.rs` without egui or
  `IonOfNotesApp` dependencies.
- Given delayed, stopped-worker, temporary-discard, failure and waiting
  screens, then `presentation.rs` renders them with shared controls and
  returns explicit choices without mutating application state.
- Given a recovery or departure choice, then `recovery.rs` applies it to the
  desktop session, workspace ownership and recovery state.
- Given the existing departure and recovery regressions, then behavior is
  preserved through the new module boundaries.

## Test scenarios

Add an architecture regression asserting that state/coordinator modules do
not reference egui or `IonOfNotesApp`, presentation does not reference
`IonOfNotesApp` and uses shared `action_button` controls, and recovery does not
render panels. Re-run the desktop transition, delayed operation, stopped
worker, save failure and close regressions.

## Plan

- [x] Observe the state, coordination, presentation and recovery coupling.
- [x] Move transition state and rules into `ui/transition/`.
- [x] Move rendering to presentation and choices to recovery.
- [x] Add architecture guards and run the focused and full suites.

The architecture regression first failed because `shutdown.rs` mixed egui
rendering with transition state. With the four transition modules separated,
all migration, close, recovery and visual interaction tests passed. The
default Cargo suite passed.
