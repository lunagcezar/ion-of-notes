# Spec 268 — Share unchanged blocks across page snapshots

## Purpose and evidence

Spec 267 measured a 24.33 ms p95 first write in a 50,000-block page and
31.57 MB allocated per write at p95. The benchmark showed a deep clone
of unchanged block payloads when an editor copy first diverges.

## Acceptance criteria

- Given an immutable page snapshot, when one block is edited in a copy,
  then unchanged blocks keep their payload storage and the old snapshot
  retains its original text.
- Given a serialized page with rich text, nested blocks and annotations,
  then its JSON shape and the ability to load older data are preserved.
- Given the same release workload as spec 267, then report the latency
  and memory tradeoffs.

## Test scenarios

Edit a page copy and check the public content of both snapshots, confirm
untouched block text storage is shared and round-trip the page through
JSON. Run the existing block, editor, CRDT and persistence tests and
repeat the release benchmark.

## Plan

- [x] Observe duplication of the untouched block payload.
- [x] Add block-level copy-on-write within the existing page model.
- [x] Verify the suite and measure the release change.

The regression first observed different memory addresses for untouched
block text. The shared-payload version passed that test and the full
Cargo suite. The release comparison and observed serialization tradeoff
are recorded in the performance roadmap.
