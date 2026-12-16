# Spec 258 — Measure copy-on-write mutation and retained memory

## Purpose and evidence

Review finding R-10 asks what a cheap snapshot costs on the first write,
during later writes and while many revisions remain live. Spec 246 measured
snapshot preparation but used only 100 blocks per edited page.

## Acceptance criteria

- Given the opt-in harness, then cloning, first mutation and steady
  mutations report separate latency and allocator-byte measurements.
- Given many retained snapshots, then unchanged and edited revisions
  report their additional live allocation separately.
- Given a large single-page fixture, then the report records its first
  edit and the docs describe the resulting investigation thresholds.

## Test scenarios

Use the public Workspace and Page interfaces in the existing opt-in
performance binary. Verify retained snapshots preserve their text while
a later revision changes. The ordinary suite skips timing workloads.

## Plan

- [x] Add isolated allocator accounting and latency samples.
- [x] Run the opt-in workloads and record observations.
- [x] Run the full default suite.
