# Spec 433 — Native video viewer capture

## Purpose and evidence

Spec 389 left the native desktop capture of the shared video dialog pending.
The existing visual matrix launches the desktop executable and captures its
rendered surface.

## Acceptance criteria

- Given a seeded page with a video, when the native screenshot preview opens
  the viewer, then it renders the dialog in each supported locale.
- Given equivalent workspace and viewer captures, when the matrix compares
  pixels, then it detects whether the viewer opened.

## Test scenarios

- Run the opt-in native visual matrix with an isolated desktop profile per
  capture and compare the English viewer with the same workspace without it.
- Inspect the captured video row and localized controls in the generated PNGs.

## Plan

- [x] Add the seeded video and capture assertion to the existing visual matrix.
- [x] Expose the video dialog through the existing screenshot preview hook.
- [x] Run the native matrix and the quality gate.

## Verification

Set `ION_OF_NOTES_VISUAL_MATRIX=1` and run
`cargo test --locked --test screenshot capture_native_desktop_visual_matrix`
on a desktop session with graphics support. The matrix is opt-in because it
creates native windows.

- Red: the desktop captured the same workspace with both preview values and
  failed the assertion that opening the viewer changed the capture.
- Green: the native matrix passed on Windows. The generated English,
  Brazilian Portuguese, and Esperanto PNGs showed the sample filename,
  formatted size, and localized upload, play, and close controls. The PNGs
  are written under `target/visual-matrix/<pid>/`.
- `./scripts/powershell/quality.ps1` passed 732 tests, formatting, Clippy and documentation
  checks.
