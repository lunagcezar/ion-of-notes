# Spec 241 — Bound routine desktop save and preview work

## Purpose and evidence

Review findings PERF-01 through PERF-03 identify work on the interactive
thread. The durable active workspace is already reconciled on restart
since spec 224.

## Acceptance and test plan

- Given a page with rich-text spans and multibyte characters, when a
  preview requests a character budget, then it returns the same prefix as
  full plain text and stops at that limit.
- Given an ordinary page patch, when the desktop queues it, then it does
  not rewrite the catalog. Workspace transitions still commit the catalog
  and restart still restores the latest durable workspace.

The existing catalog restart integration test exercises the persisted
artifact. The bounded excerpt has a model integration regression.

## Tasks

- [x] Verify a red preview test.
- [x] Reuse borrowed text fragments and bound preview work.
- [x] Remove catalog writes from the routine page-only path.
- [x] Run the full suite.

The background worker still owns full snapshots for write jobs. Compact
atomic adapter payloads require a compatible fallback for adapters whose
page operation persists the whole document, as well as ordering and
recovery coverage before that port can be changed.
