# Spec 0714 — Bounded CRDT text reconciliation

## Purpose and evidence

R22-02 measured quadratic Myers trace growth on large text replacements.
Keep the editor's unchanged runs for ordinary edits and bound the search
when a snapshot replaces a substantial amount of text.

## Acceptance criteria

- Given a large Unicode replacement, when comparing snapshots, then the
  diff reproduces the exact target and retains the shared prefix and suffix
  within a bounded memory budget.
- Given two small changes around a large unchanged run, when reseeding the
  document, then the unchanged run remains anchored for offline edits.

## Test scenarios and plan

1. Exercise a large replacement in the model suite under a process memory cap.
2. Exercise distant small changes and the existing CRDT offline-order tests.
3. Trim common edges, cap Myers search and fall back to a replacement of the
   changed interval when the budget is exhausted.

The existing CRDT integration suite covers the reseed path. This comparison
adds no startup, network or persistence boundary.

## Verification

The debug model regression compares 12,000 replaced Unicode characters and
88,000 unchanged characters between two small edits. With `ulimit -v 524288`,
the original executable aborted on allocation (exit 134). The same test
passed under the same cap after the change. The Myers trace is limited to
about 1 MiB of offsets on a 64-bit build. Larger edit distances replace the
trimmed interval, which can include internal unchanged runs.

Both REST snapshot offline-order tests and the non-ASCII reseed test passed.
Formatting and Clippy passed for desktop and server-only profiles. The
server-only manifest still emits the existing unused `url` warning.


`cargo test --locked --workspace --all-targets --no-fail-fast` passed all targets.
