# Spec 329 - Deliberate typing debounce and bounded pending writes

Reduce unnecessary local disk writes while typing by making the edit debounce
deliberate and bounding how long edits can stay in memory under continuous
typing. Preserve forced flushes on navigation, switching, reload and close.

## Acceptance criteria

- Given rapid typing with idle pauses shorter than the typing debounce, when
  the diff keeps changing, then persistence waits until the idle pause or the
  bounded maximum hold interval is reached.
- Given continuous typing longer than the maximum hold interval, when the
  interval elapses, then one pending commit still runs so in-memory changes
  cannot stay unpersisted indefinitely.
- Given navigation, workspace switch, reload or window close, when it happens,
  then pending edits are still force-flushed before completion.
- Given a failed write, when it is retried, then the next retry waits for a
  fresh debounce window instead of firing every frame.

## Test scenarios and plan

1. Add tests for the typing debounce, maximum hold and retry window reset.
2. Update the desktop debounce constant and pending-edit timer, keeping the
   existing pure `PendingEdits::new(seconds)` behavior for explicit windows.
3. Run the UI/persistence suites, documentation checks and full gate; update
   requirements and the persistence notes about bounded crash exposure.

## Verification

- `PendingEdits::typing()` uses a 1 s quiet period and a 5 s maximum hold;
  navigation, workspace switching, reload and close still force a flush, and a
  failed write resets the retry window. Edits during the pending window stay in
  memory; a crash before flush loses at most that bounded window, while
  failure retries keep the visible workspace and offer recovery export for
  temporary workspaces.
- Pending-edit tests and the UI/persistence suites pass. The structural-save
  UI test waits out the typing debounce before asserting the saving toast.
  Spec 340 later raises the quiet period to 5 s while keeping the 5 s maximum
  hold and forced flush on close.
