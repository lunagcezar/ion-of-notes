# Spec 252 — Scope background results to their originating session

## Purpose and evidence

The review identifies results that outlive an endpoint or workspace
selection. A request slot or channel that is replaced on transition may
serve as its ownership boundary. Page imports, covers and account state
also need to distinguish two sessions with the same workspace ID.

## Acceptance criteria

- Given an unfinished server connection, when an explicit connection to
  another endpoint starts, then the newer request can complete immediately
  and the earlier result cannot publish its client or credentials.
- Given workspace-scoped file work, when leaving and reopening the same
  workspace, then the older completion cannot change the new session.
- Given account, remote worker or provider results, when their owning
  session or configuration changes, then replaced result channels are no
  longer observed.

## Test scenarios

Hold the old endpoint's workspace response on a loopback server. Start a
second connection through the public desktop entry point and verify the
second endpoint's page renders while the first request is still held.
Existing workspace switch tests cover clearing remote and editor state.

## Plan

- [x] Reproduce a superseded connection remaining authoritative.
- [x] Use fresh connection result slots and scope file jobs by generation.
- [x] Document the ownership of existing channels and run the full suite.
