# Spec 0790: Correct benchmark methodology for revision, traffic and conflict checks

## Purpose and scope

Close the R30-11 benchmark methodology findings. Revision fixtures now carry
coherent revision metadata and a non-empty digest. Receipt benchmarks write
real durable receipts through SQLite instead of measuring an in-memory map key
count as bytes. Remote-edit traffic uses a real Axum listener and HTTP client
to measure page PATCH payload/response and the follow-up full-workspace
confirmation traffic. The release conflict benchmark runs the real
`ConfirmationController` instead of comparing block arrays manually. The
AccessKit release benchmark asserts projected block-node cardinality and total
tree size instead of printing elapsed time only.

## Evidence used

- R30-11: revision fixtures left `revision_digest` empty; receipt bytes printed
  `store.len()`; remote traffic was synthetic arithmetic; release conflict
  comparison filtered blocks directly; AccessKit benchmark did not verify
  projected node cardinality; revision benchmark was only recorded in debug.
- `tests/revision_perf.rs`, `tests/release_perf.rs`, spec 0785 controller.

## Acceptance criteria

- **Given** revision benchmark fixtures, **then** revision digest matches
  recomputation, is 64 hex characters and is included in encoded snapshots.
- **Given** receipt matrix sizes 10/100/1,000, **then** receipts are stored and
  loaded through a real SQLite adapter and `bytes` is the serialized stored
  receipt/key payload size, not an entry count.
- **Given** remote traffic sizes, **then** a real Axum server and HTTP client
  execute one page PATCH and the follow-up workspace confirmation GET, printing
  request/response body bytes and elapsed times; traffic sizes can be overridden
  for reduced local runs.
- **Given** release conflict blocks, **then** `ConfirmationController::confirm`
  reports exactly one conflict per divergent block and retains the local draft.
- **Given** release AccessKit frames, **then** the projected tree contains
  exactly one accessible block node per page block and at least the chrome
  nodes beyond them.
- **Given** default gates without the opt-in environment variables, **then**
  these timing benchmarks return immediately.

## Test scenarios

- Reduced local verification:
  `ION_OF_NOTES_PERF=1 ION_OF_NOTES_REVISION_PERF_SCENARIOS=100 ION_OF_NOTES_REVISION_PERF_TRAFFIC_BYTES=10240 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`
- Reduced release-harness verification:
  `ION_OF_NOTES_RELEASE_PERF=1 ION_OF_NOTES_RELEASE_PERF_BLOCKS=10 ION_OF_NOTES_RELEASE_PERF_GROUPS=2 cargo test --features desktop --test release_perf -- --nocapture --test-threads=1`
- Default suite compiles all targets.

## Plan and task list

1. Repair revision fixture metadata/digest and replace the synthetic receipt
   map with real SQLite receipt storage and byte accounting.
2. Replace synthetic traffic sizing with a real Axum/HTTP PATCH and workspace
   confirmation exchange.
3. Use the real confirmation controller for release conflict comparison and
   assert AccessKit projected cardinality.
4. Run reduced opt-in harnesses and commit docs.

## Verification

- Green reduced runs printed:
  - revision 100 pages: coherent digest, 102,607-byte snapshot; SQLite
    receipts 10/100/1,000 = 0.48/4.65/47.30 ms with 2,240/22,490/225,890
    serialized payload bytes; real Axum 10 KiB traffic: PATCH request 1,020 /
    response 1,060 bytes, confirmation 17,484 bytes.
  - release harness 10 blocks/2 groups: 10 controller conflicts with local
    draft retained; AccessKit nodes 40 with 10 block nodes; E2EE/MLS primitives
    executed successfully.
- Full default sizes are run separately in spec 0792.
