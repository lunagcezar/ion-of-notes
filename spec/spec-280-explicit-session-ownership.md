# Spec 280 — Give desktop session handles explicit ownership states

## Purpose and evidence

Review finding R4-06 identified that a workspace operation moved the real
client and catalog into a worker thread and temporarily replaced them with
placeholder objects in the window. Other code could not tell from the type
that the real session was unavailable.

## Acceptance criteria

- Given an available desktop session, then its client and catalog are owned
  together by one explicit available state.
- Given a workspace operation starts, then the handles are taken from the
  available state and the session enters an in-operation state without
  constructing substitute client or catalog objects.
- Given the worker returns, then the same handles are installed back into the
  available state; given the worker stops, then the session enters an explicit
  recovery state and recovery actions replace it with a verified profile.
- Given client or catalog access during an unavailable state, then one
  checked boundary rejects it instead of exposing placeholder state.

## Test scenarios

Exercise the public ownership state invariants in `tests/app.rs`. The existing
headless workspace import, catalog transition, delayed operation and stopped
worker regressions verify handle restoration and recovery through the real
desktop frame.

## Plan

- [x] Observe temporary placeholder handles during workspace operations.
- [x] Introduce `DesktopSessionHandles` and `SessionOwnership` states.
- [x] Take and restore handles through the operation worker without placeholders.
- [x] Run the focused desktop regressions and full suite.

The ownership regression first failed to compile because the session state
types did not exist. Desktop import, switch and worker-stop regressions passed
with explicit handle ownership, and the default Cargo suite passed.
