# Spec 0754: Deterministic visual matrix date and locale isolation

## Purpose and scope

Close R28-08. The visual matrix asserted a hardcoded calendar year for the
canonical media filename and every scenario shared one locale mutex using
`unwrap()`, so a failure poisoned the mutex and caused cascading `PoisonError`
failures in unrelated tests. Media filename assertions now validate the
canonical prefix, date shape and extension without depending on the wall clock,
and locale locks recover from poisoning so one failing scenario stays isolated.

## Evidence used

- R28-08: full suite reported 16 cascading failures on 2027-01-01 because the
  image-drop test expected `image-block-workspace-home-2026` and subsequent
  visual scenarios panicked acquiring the poisoned `VISUAL_LOCALE` mutex.
- `src/media.rs::next_media_name` generates the date suffix from the current
  timestamp.
- `tests/visual_matrix.rs` scenarios.

## Acceptance criteria

- **Given** any current date, **then** the image-drop visual test accepts the
  canonical media name when it has the workspace/page prefix, an eight-digit
  date suffix and the `.webp` extension.
- **Given** a visual scenario panicked while holding `VISUAL_LOCALE`, **then**
  later scenarios still acquire the locale lock instead of failing with
  `PoisonError`.
- **Given** the desktop visual matrix, **then** every scenario passes without
  wall-clock year assertions.

## Test scenarios

- `cargo test --features desktop --test visual_matrix` (including
  `dropping_an_image_in_the_editor_persists_an_image_block` and
  `native_image_drop_without_pointer_uses_the_last_editor_boundary`).

## Plan and task list

1. Replace every direct locale mutex `unwrap` with a shared poison-recovering
   lock helper.
2. Replace the fixed-year filename prefix assertion with canonical prefix,
   date-format and extension assertions.
3. Run the visual matrix and update docs/changelog/index.

## Verification

- Green: all 20 visual matrix scenarios pass on 2027-01-01 with no
  wall-clock-dependent filename assertion.
