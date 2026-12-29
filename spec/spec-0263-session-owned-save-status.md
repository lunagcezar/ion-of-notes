# Spec 263 — Scope save status to the desktop workspace session

## Purpose and evidence

Review finding R3-04 identified that an earlier workspace's failed or
completed save can remain visible after changing the client or workspace.

## Acceptance criteria

- Given a local save confirmation, when another local workspace becomes
  active, then the new workspace starts without that confirmation.
- Given a request error or an in-flight durability receiver, when a new
  workspace session is installed, then its initial save state is clean.
- Given a transition blocked by an outstanding save, then the old
  workspace retains its failure and the ability to recover.

## Test scenarios

Edit a page in a headless desktop, observe the durable confirmation from
its background writer and activate another catalog workspace. Verify the
destination starts without the previous save indication. Retain the
existing save recovery and acknowledged transition regressions.

## Plan

- [x] Observe the stale durable confirmation in another workspace.
- [x] Reset the whole save state at the session installation boundary.
- [x] Run the focused regression and the full suite.

The regression observed the source write confirmation after opening the
destination. The destination starts without stale feedback after the
session reset. The full Cargo suite passed.
