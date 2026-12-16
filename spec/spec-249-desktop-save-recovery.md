# Spec 249 — Show local save status and recover failed writes

## Purpose and evidence

Review finding R-03 distinguishes queue admission from durability. A
background failure can occur after a desktop edit request succeeds.

## Acceptance criteria

- Given local edits accepted into the queue, when the worker has not
  acknowledged the write, then the editor indicates that saving is pending.
- Given an asynchronous storage failure, when the editor observes it, then
  it exposes a retry action and keeps the workspace editable.
- Given a recoverable failure, when the user chooses retry, then the worker
  writes a full snapshot in order, acknowledges it and clears the failure
  without requiring an extra edit.

## Test scenarios

Exercise the active desktop frame with a store that fails the first write.
Activate the retry by its accessibility node and inspect the persisted page.
The existing persistence suite covers recovery through a full snapshot on
injected adapter failure. This change keeps the existing startup wiring.

## Plan

- [x] Observe missing failure and retry affordance.
- [x] Track local acknowledgments separately from the request baseline.
- [x] Queue a full ordered recovery on explicit retry and confirm the result.
- [x] Run the full suite.
