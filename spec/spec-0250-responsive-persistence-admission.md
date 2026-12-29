# Spec 250 — Keep desktop edit admission responsive

## Purpose and evidence

Review finding R-04 identifies a stalled foreground when the ordered
persistence queue reaches capacity. The desktop already owns a pending
edit diff and can retain it until admission is possible.

## Acceptance criteria

- Given the bounded writer at capacity, when the desktop is ready to
  submit edits, then it can inspect admission capacity without blocking.
- Given more changed pages than available slots, when a desktop edit
  batch is submitted, then only the admitted prefix advances the
  request baseline. The remaining diff is retried on later frames.
- Given a reload while edits are waiting for admission, then the editor
  retains its local changes until those edits can be submitted.
- Given non-desktop callers and repeated store writes, then the existing
  ordered blocking semantics and acknowledgment barriers remain intact.

## Test scenarios

Fill the queue while a controlled adapter pauses its first write. Check
admission through the public server interface, then release the write
and verify full capacity returns after the barrier. Existing integration
coverage checks FIFO order under saturation and desktop save confirmation.

## Plan

- [x] Observe the missing queue admission contract.
- [x] Track worker queue occupancy across writes and barriers.
- [x] Apply desktop admission limits and keep pending edits scheduled.
- [x] Run the full suite.
