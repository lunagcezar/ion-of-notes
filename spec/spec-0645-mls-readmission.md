# Spec 0645 — Re-admit removed MLS devices

## Purpose and evidence

R19-02 reproduced a removed MLS recipient that could not rejoin the same page
group after the owner granted access again. Its persistent checkpoint still
contained the old inactive local group, so OpenMLS rejected the fresh Welcome
with `GroupAlreadyExists`.

## Scope

Use OpenMLS's Welcome join builder with supported old-group replacement, and
expose an explicit local group lifecycle (`Absent`, `Active`, `Removed`). The
previous checkpoint remains durable until the new device state is validated,
stored and reopened.

## Acceptance criteria

- Given a recipient removed from a shared page, when the owner grants access
  again with a fresh KeyPackage, then the same device accepts the new Welcome
  and can open and edit the page.
- Given a persisted removed-group checkpoint, when the device is reopened
  before re-admission, then it still reports `Removed` and replaces the group
  only after a valid Welcome.
- Given a valid Welcome for another page, when joining, then the old group is
  not replaced.
- Given a re-admitted group, when the checkpoint is stored and reopened, then
  both devices share the new epoch key.

## Test scenarios

1. Extend `mls_client_recovers_after_restart_and_rotates_shared_content` with
   removal, fresh KeyPackage publication, grant, refresh, edit and save.
2. Extend the checkpoint round-trip test with persisted `Removed`, re-admission
   and reopen.
3. Existing wrong-page join test remains green.

## Plan

1. Build the staged Welcome through `StagedWelcome::build_from_welcome`.
2. Request `replace_old_group()` only after OpenMLS has validated the Welcome.
3. Add and verify `MlsGroupLifecycle` diagnostics.

## Verification

Red: refresh after re-admission failed with
`Mls("stage welcome: GroupAlreadyExists")`. Green: both the integration
readmission scenario and the persisted checkpoint re-admission pass.
