# Spec 277 — Publish and retry the desktop catalog asynchronously

## Purpose and evidence

Review finding R4-01 identified that a confirmed structural snapshot and the
catalog retry button wrote the catalog synchronously on the egui thread.
Catalog publication now runs through one ordered background writer with at
most one in-flight write and one coalesced pending proposal.

## Acceptance criteria

- Given a confirmed workspace snapshot, when the catalog write is held, then
  desktop frames continue to render while the previously published catalog
  remains current.
- Given consecutive revisions while one write is in flight, then they are
  written in submission order with only the latest pending proposal replacing
  superseded ones; an older revision never overwrites a newer one.
- Given a rejected catalog write, then retry submits the same proposal in the
  background without replacing the published catalog before acknowledgment.
- Given a close request while catalog publication is pending, then close waits
  for publication or the existing departure deadline and offers recovery.

## Test scenarios

Use an injected catalog writer that holds each write on a channel. Exercise
ordered revision coalescing, asynchronous retry and published-copy retention
in `tests/app.rs`; drive a structural edit and close request through the
headless desktop frame in `tests/ui.rs` while the catalog write is held.

## Plan

- [x] Observe the synchronous catalog write on the frame path.
- [x] Route catalog publication and retry through one ordered writer.
- [x] Wait for pending publication during departure and keep frames responsive.
- [x] Run the focused regressions and full suite.

The ordered-publication and retry regressions first failed to compile because
the catalog had no asynchronous submission or polling API. With the writer
queue, the desktop test rendered while the catalog write was held, close
waited for it, and the default Cargo suite passed.
