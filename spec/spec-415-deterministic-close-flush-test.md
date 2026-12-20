# Spec 415 — Deterministic close-flush regression

## Purpose and evidence

Resolve R7-07. `close_flushes_pending_typing_before_the_debounce_elapses`
failed on a clean full run and passed on rerun because it waits on a wall-clock
deadline while rendering under parallel contention.

## Acceptance criteria

- The test uses deterministic synchronization (injected catalog writer/acknowledgment and bounded polling) with no timing-sensitive failure under parallel suite load.
- The UI suite is run repeatedly (or timing-sensitive tests serialized) and passes deterministically.
- Flaky failures are recorded as defects rather than verification notes.

## Test scenarios (written before implementation)

- `tests/ui.rs` — repeated run of close-flush test and full UI suite.
- `scripts/quality.ps1`/`quality.sh` — CI runs UI suite deterministically.

## Design

Replace wall-clock deadline loop with channel-based writer completion/barrier notification or deterministic polling of the controlled writer while rendering; ensure no real-time assertion depends on CPU scheduling. Add repeated-run CI check if needed.

## Plan

- [ ] Replace timing loop with deterministic acknowledgment.
- [ ] Run UI suite repeatedly.
- [ ] Update verification notes/quality gate.
