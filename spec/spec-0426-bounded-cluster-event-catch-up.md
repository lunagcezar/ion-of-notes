# Spec 426 — Report bounded cluster catch-up progress

## Purpose and scope

Address R8-06. Apply at most one page per pull and expose the applied
sequence and the target observed from that page. The router's periodic
consumer can continue from the acknowledged sequence.

## Acceptance criteria

- Given more than 256 retained events, when a node pulls once, then it
  applies at most 256 and reports the applied and observed target sequences.
- Given a request requires the clustered projection, when the pull reports
  remaining events through its observed target, then the operation reports
  temporary unavailability until it can catch up. A completed reset also
  makes an authoritative projection available.
- Given a caller repeats a pull, when the next page reaches its observed
  target, then progress reports that it is current.

## Test scenarios and plan

- [x] Use two nodes and a real loopback request to verify the pending backlog
  blocks projection-dependent requests and that catch-up allows a retry.
- [x] Use the cluster fixture to verify the bounded target, the last applied
  sequence and progression to the next page.
- [x] Wire required projection entry points and keep periodic background pulls
  bounded. Run the cluster smoke and integration suites.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  clustered_request_requires_the_projection_to_catch_up` returned HTTP 200
  while a second page of events remained to apply.
- Green, `cargo test --locked --no-default-features --test cluster` (21 tests,
  including the HTTP smoke) and `cargo test --locked --all-targets
  --no-default-features --no-fail-fast --quiet` (534 tests).
- Green, `cargo fmt --check` and
  `cargo clippy --lib --no-default-features -- -D warnings`.
