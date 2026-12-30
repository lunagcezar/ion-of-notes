# Spec 0717 — Desktop title bar pointer ownership

## Purpose and evidence

The Linux window starts moving on the first click of title-bar controls.
The desktop registers a window-drag interaction across the full title bar,
including the tabs and window controls.

## Acceptance criteria

- Given a primary click on a title-bar control, when the press and release
  reach the window, then that control responds once. The press issues no
  native window-drag command.
- Given a primary press on the empty title strip, when the window can move,
  then it issues a native drag command while the pointer is still down.
- Given the resize border, when the user presses it, then resize retains
  ownership of the pointer.

## Test scenarios and plan

1. Test the press and release independently on a window control and press
   the empty strip in the normal egui app loop.
2. Narrow the window drag target to unused title strip space.
3. Run the desktop geometry/input suite and capture the native Linux chrome.

## Verification

The UI regression failed before the fix when pressing the minimize control
produced `StartDrag`. It now checks the first click of Minimize and New tab,
the drag command in the empty strip and resize ownership at the top border.

`cargo test --locked --workspace --all-targets --no-fail-fast`, formatting
and both Clippy profiles passed. The Linux binary captured its title bar
through `--screenshot` in an isolated profile. Pointer dispatch was verified
with egui input frames. The server-only manifest still emits the existing
unused `url` dependency warning.
