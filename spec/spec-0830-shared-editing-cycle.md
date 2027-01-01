# Spec 0830: Shared recovery/edit cycle controller

## Purpose and scope

Close R32 conflict/edit lifecycle consolidation. Add `EditingCycle` and
`EditingPhase` in `ion-model` as the shared Clean/Dirty/Saving/
ConfirmationPending/Conflicted/RecoveryRequired controller for conventional
and encrypted editors. Absorbing conflict and recovery states suspend autosave
until explicit resolution/recovery; session switches rebind cleanly when no
draft is restored.

## Evidence used

- R32 architecture recommendation for a shared edit lifecycle and recovery
  controller.
- Conventional persistent conflicts from spec 0825 and encrypted draft state
  from spec 0829.

## Acceptance criteria

- **Given** a local draft, **then** the cycle moves Clean -> Dirty -> Saving ->
  ConfirmationPending -> Clean/Dirty according to save decisions.
- **Given** unresolved conflict, **then** repeated observations with zero new
  conflicts keep Conflicted and block save until explicit resolution.
- **Given** recovery required, **then** the phase stays absorbing until
  recovery completes; session switch clears conflict state according to the
  restored draft flag.
- **Given** conventional desktop saves, **then** conflict gating/editor state
  are driven by the shared cycle; E2EE editor updates the same cycle on edits,
  conflicts, save, recovery and resolution.

## Test scenarios

- `tests/model.rs::shared_editing_cycle_keeps_conflicts_and_recovery_absorbing_until_resolved`
- Conventional conflict UI/autosave tests and encrypted conflict tests.

## Plan and task list

1. Add model cycle with explicit absorbing-state transitions.
2. Wire conventional desktop commit/confirmation/resolution/session and E2EE
   editor transitions to the cycle.
3. Verify model and desktop conflict suites and commit.

## Verification

- Model lifecycle test passed all transitions including repeated conflict and
  recovery absorption.
- Desktop conflict UI suite 6 passed including autosave suspension, repeated
  confirmation, remote deletion, keyboard/accessibility and E2EE restore.
