# Spec 240 — Report desktop save errors

## Purpose and evidence

Review findings CQ-01 and P-04 identify discarded save errors. A page
batch can partly succeed before the transport rejects a request.

## Acceptance and test plan

- Given an ordered page batch, when a request fails, then the result
  identifies the acknowledged prefix and retains the typed failure.
- Given an unsuccessful desktop save, when the editor redraws, then it
  displays the failure and retries outstanding edits after debounce.
- Given a catalog write error, when saving or importing, then the editor
  surfaces the error.

Exercise the partial batch through the public client and request transport.
Existing persistence and remote suites cover the unchanged listener wiring.
No new artifact smoke test is needed.

## Tasks

- [x] Write and run the failing partial batch test.
- [x] Retain the failure and report it in the desktop.
- [x] Run the full suite.
