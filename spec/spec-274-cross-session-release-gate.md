# Spec 274 — Require release durability and recovery checks

## Purpose and evidence

Review finding R3-11 and the final roadmap call for a release gate that
exercises session-scoped durability, recovery and defensive contracts.
The existing release workflow packages artifacts without a shared check.

## Acceptance criteria

- Given a candidate release, then both artifact publishing jobs wait for
  the assurance job on Linux and Windows.
- Given a document written through the packaged server's API, then a
  fresh authenticated session after a process restart can read it from
  the same SQLite database.
- Given a failed test or smoke, then the workflow does not publish
  either platform's artifact.

## Test scenarios

Run the existing desktop recovery, authorization, account, transport and
scope regressions. Verify the workflow dependency through the deployment
drift test. Exercise the release server binary with a synthetic owner,
a loopback listener and an isolated SQLite file across two processes.
The smoke uses no external services.

## Plan

- [x] Observe that both publisher jobs can run without assurance.
- [x] Add the shared release job and a restart-aware runtime smoke.
- [x] Run the smoke, release check commands and full Cargo suite.

The workflow regression first failed because the assurance job was missing.
After wiring both publishers to the matrix, the deployment test and YAML
parse passed. The full Cargo suite and headless assurance tests passed.
The Windows release binary started twice against the same temporary SQLite
file and a fresh owner session read the saved page. The hosted workflow
will exercise the configured jobs on a release tag.
