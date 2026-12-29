# Spec 0638 — Native encrypted page editor

## Scope and evidence

R18-01 closed the conventional plaintext save path. The existing typed
encrypted-page API already supports complete page payloads with optimistic
revisions. Add an editor within the desktop workspace that calls this API
without putting decrypted pages in the conventional workspace projection.

## Acceptance and scenarios

- Given an unlocked encrypted workspace, when a user creates or selects a
  page, edits its title or text blocks and saves, then a SQLite reopen
  recovers the exact content from its encrypted record and the conventional
  workspace remains empty.
- Given an existing page, when a text block is edited, then its page identity,
  block structure and formatting survive the encrypted round trip.
- Given a remote connection, when the editor lists or saves pages, then the
  blocking request runs off the frame thread. Departure waits for an in-flight
  save, and an optimistic conflict leaves the draft in memory with an error.
- Given an explicitly locked or revoked session, when the workspace is drawn
  again, then there are no titles, blocks or editable drafts on screen.
- Conventional pages retain the regular editor. Media, databases and
  collaborative sharing are separate from this text editor.

## Plan

Start with a headless desktop interaction against SQLite. Add an isolated
editor state, render the page list and text, and connect save acknowledgments
to lock and departure. Reuse the encrypted page codec and transport.

## Verification

The SQLite interaction exercises the shipped typed-request persistence seam.

Red: the headless SQLite interaction could not find the encrypted page
creation control. Green: the interaction creates a page, enters title and
block text, saves, opens a second SQLite connection, decrypts the saved
record and verifies that the title and block text are hidden after lock. The
fixture scan checks those strings in the database directory.

The HTTP regression gates the first write while the user edits again and
requests close. After the gate opens, it verifies the exact second edit and
revision through a fresh client. The UI checks are headless.

The first full run found a missing locale key and two regressions in access
to the encrypted Share status popover. The editor now uses the shared
Untitled translation and exposes the existing Share action.

Final verification passed with `cargo fmt --all --check`, both
`cargo clippy --locked --all-targets -- -D warnings` and
`cargo clippy --locked --all-targets --no-default-features -- -D warnings`,
and `cargo test --locked --all-targets --no-fail-fast` with loopback access
(961 passed across 91 targets).
