# Spec 261 — Acknowledge saves before replacing the desktop client

## Purpose and evidence

Review finding R3-02 and ADR-018 identify connect and disconnect replacing
the client after requesting a save, without waiting for its acknowledgment.

## Acceptance criteria

- Given a pending remote write followed by more edits, when disconnecting,
  then the desktop retains its remote client until both edits reach the
  server.
- Given a successful new connection with pending local changes, when the
  desktop prepares to install it, then the old local profile reaches its
  durability barrier before the server workspace becomes active.
- Given a failed save, then the workspace and old transport remain
  available and the desktop shows recovery controls.

## Test scenarios

Reuse the loopback server and real eframe viewport integration to exercise
disconnect while a remote write is held. Verify the departing title through
a new client after switching. A paused local store exercises transport
installation after a local barrier.

## Plan

- [x] Observe the missing disconnect acknowledgment.
- [x] Route successful connections and disconnect through the existing
  departure handshake.
- [x] Verify recovery of pending edits and run the full suite.

The disconnect regression first failed to compile because no acknowledged
disconnect entry point existed. Both transition tests and the full suite
passed after routing the transitions through the save barrier.
