# Spec 491 - Deterministic remote departure clock and pending-reason diagnostics

## Purpose and scope

Correct R14-07: the remote close/disconnect integration tests advanced egui
application time by 0.5 s on every rendered frame while real network work ran
independently. Fast frame loops could reach the 30-second departure deadline
before a real HTTP response returned, failing tests even though both edits
reached the server. The desktop also exposed only generic waiting/failure text,
making a stalled departure hard to attribute to remote commit, CRDT
acknowledgment, catalog publication, local persistence or an account operation.

## Reproduced failure sequence

1. A gated remote edit is in flight and a second edit is typed.
2. The test loop renders frames to wait for real network acknowledgement.
3. Each render adds 0.5 s of simulated application time.
4. Within 60 fast renders, `deadline_readiness` declares the departure failed
   ("Saving did not finish in time.") even though the server request is still
   legitimately in flight.
5. The test fails with "disconnect did not install the local workspace" or
   "close never received both acknowledgments"; a diagnostic probe showed the
   server already contained both edits.

## Acceptance criteria

- Rendering a frame never implicitly changes simulated application time in
  remote tests; tests advance time explicitly only when exercising debounce or
  departure deadlines.
- Close and disconnect with successful acknowledgement pass deterministically;
  repeated stress runs do not depend on frame/network scheduling.
- Acknowledgement delayed until just before the deadline still completes
  close; acknowledgement delayed until after the deadline enters failure state
  and exposes the pending reason instead of silently closing.
- `IonOfNotesApp::pending_departure_reason()` returns an observable
  `DeparturePendingReason` derived from the existing readiness checks while a
  departure is pending (and retains the last reason for failure diagnostics).
- Existing account/workspace departure messages and behavior remain intact.

## Design and implementation

- `src/ui/transition/state.rs`: added public
  `DeparturePendingReason::{RemoteCommit, CrdtAcknowledgment, LocalPersistence,
  CatalogPublication, AccountOperation, WorkspaceTransition, LocalEdits,
  VideoOperation}` and stored an optional reason in `PendingDeparture`.
  `DepartureReadiness::Pending` now carries the reason.
- `src/ui/transition/readiness.rs`: each existing readiness return supplies the
  reason from the actual condition (account operation, video wait, catalog
  publication, remote commit, CRDT/update acknowledgment, uncommitted local
  edit, local persistence barrier, deadline failure). No parallel decision
  state machine was added. `pending_departure_reason` exposes the field.
- `src/ui/transition/coordinator.rs` updates the stored reason on pending or
  local-barrier transitions, clears it on `Ready`, and retains the last reason
  when a pending departure transitions to failure so failures report the stage
  that was unresolved.
- `src/ui.rs` / `src/ui/transition/mod.rs` re-export `DeparturePendingReason`.
- `tests/remote.rs`:
  - `render_remote_frame` takes a `Cell<f64>` clock and a `&mut
    IonOfNotesApp` argument instead of advancing time implicitly; tests call
    `time.set(...)` explicitly (for example +5 s to cross typing debounce, +29 s
    near deadline, +31 s past deadline).
  - `departing_during_a_remote_write` supports Normal, NearDeadline and
    PastDeadline modes. Failure/assertion messages include the pending reason
    and visible labels.
  - Added `remote_close_acknowledged_just_before_deadline_completes`,
    `remote_close_acknowledged_after_deadline_reports_pending_reason`, and
    repeated close/disconnect stress cases (five iterations each).

Alternatives considered:
- *Keep auto-advancing at a smaller increment*: still scheduling-dependent;
  rejected.
- *Store a separate transition status enum maintained beside readiness*:
  rejected because it duplicates the existing decision state; deriving the
  reason inside the existing checks keeps one source of truth.

## Tests (red before implementation, green after)

- Existing `closing_during_a_remote_write_saves_the_newer_edit` and
  `disconnecting_during_a_remote_write_saves_the_newer_edit` now pass without
  time advancing during network waits.
- New near-deadline test advances the clock +29 s while the write is gated,
  asserts a pending reason and no failure, then releases the gate and observes
  closure.
- New past-deadline test advances the clock +31 s, asserts the failure screen
  and retained pending reason (`Some(RemoteCommit)` in the fixture) and then
  releases the gate so the first edit still reaches the server; no silent close
  occurs and the second edit remains unacknowledged.
- Repeated close/disconnect tests run five consecutive scenarios each.
- Before the fix, the auto-advancing helper reproduced intermittent deadline
  failure while the server held both edits.

## Verification

- `cargo test --locked --features desktop --test remote -- --test-threads=1`
  passed all 32 tests on 2026-12-21.

## Remaining limitations

- The remote tests still exercise a simulated egui context and loopback HTTP
  server, not the packaged desktop against a production TLS server.
- Pending reason categories describe confirmed local state; user-facing copy
  remains the existing waiting/failure presentation and can be progressively
  specialized in a later UI change.
- Physical Android lifecycle verification remains outstanding (spec 503).
