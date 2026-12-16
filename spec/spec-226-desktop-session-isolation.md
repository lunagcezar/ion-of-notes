# Spec 226 - Isolate desktop session state

The desktop clears account- and workspace-scoped state through one session
transition whenever the local workspace or the active client changes.
Device preferences remain available throughout the transition.

## Acceptance criteria

- Given search filters, undo history or drafts from the previous workspace,
  when a different workspace opens, then those values cannot affect it.
- Given pending background work, when the active client changes, then old
  results no longer update the new session.
- Given a failed workspace switch, then the previous session remains usable.

## Plan and tests

1. Drive the workspace picker and Search in a desktop interaction fixture.
2. Consolidate state resets for local workspace and account transitions.
3. Run the desktop and default integration suites.

The integration test initially failed to compile at the missing desktop
activation interface. It now invokes the same activation operation used by the
workspace picker and renders Search before and after switching.
