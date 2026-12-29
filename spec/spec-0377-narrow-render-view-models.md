# Spec 377 - Narrow renderer view models for sidebar, content and chrome

Reduce coupling from renderers to the whole `ViewState`: give the remaining
sidebar, content and chrome renderers narrow view structs containing only the
fields they read, one renderer at a time, with no visual or behavioral change.

## Purpose and scope

- Inventory the fields each remaining renderer reads from `ViewState`;
  introduce narrow view structs (following existing `AiView`, `ServerView`,
  `SettingsView`, `SharingView` patterns) and construct them at the call site
  in `render.rs`/`app.rs`.
- Move renderers to accept the narrow view instead of `ViewState`; keep egui
  rendering behavior, layout, painter order and command emission identical.
- One renderer per slice/commit (sidebar, content, chrome), keeping UI tests
  and visual matrix green; avoid adding abstractions without a consumer.
- Update architecture/refactoring docs and tests that assert view boundaries.
- Out of scope: visual redesign, new commands, egui theme/constant changes,
  splitting the large renderer files solely for line count.

## Evidence

- `docs/engineering/refactoring-roadmap.md` §3 defers: "The settings pages now receive only
  `AiView`, `ServerView`, `SettingsView` or `SharingView`; the remaining
  renderers still receive `ViewState` for shared fields. Narrow sidebar/content/
  chrome one renderer at a time."
- `src/ui/view.rs` defines `ViewState`; `src/ui/render/` modules render chrome,
  sidebar and content; `src/ui/app.rs` passes the snapshot.
- UI regression tests: `tests/ui.rs`, `tests/visual_matrix.rs`,
  `tests/screenshot.rs`, `tests/i18n.rs`.

## Acceptance criteria

- Given a renderer after narrowing, when it renders, then it receives only a
  dedicated view struct with the data it needs (no `ViewState` parameter), and
  the call site builds that view from the snapshot.
- Given the same workspace/state, when rendered before and after the change,
  then layout, pixels/screenshots, commands emitted and interactions match
  (existing UI tests and visual matrix pass without expected-output changes).
- Given each slice, then only one renderer family is changed at a time and the
  compiler confirms no hidden `ViewState` dependency remains in that renderer's
  submodules.
- Given shared helper widgets, they continue receiving the narrow values they
  need rather than re-borrowing `ViewState`.
- Given docs, then the roadmap records sidebar/content/chrome as completed and
  describes the narrow-view pattern for future renderers.

## Test scenarios (written before implementation)

1. Existing UI suites (`tests/ui.rs`, `tests/visual_matrix.rs`,
   `tests/i18n.rs`, screenshot tests) act as behavior regression gates for
   each slice.
2. Add a compile-time/structural test or code review check: renderer function
   signatures accept narrow view types, not `ViewState`; view structs are
   constructed from `ViewState` in one place.
3. Screenshot/manual comparison of representative states where needed (no
   golden churn expected).

## Design

- Define view structs close to their render module (or in `ui/view.rs` if
  shared) with borrowed/cheap fields (`&str`, slices, copy scalars, references
  to palette/data views) to avoid cloning on the render path.
- Keep conversion from `ViewState` explicit and side-effect free; renderers
  never mutate state and continue returning commands.
- Do not break existing composed views; add only fields proven used by the
  renderer branch.

## Plan

- [ ] Choose first renderer (sidebar or chrome), list used fields, add view
  struct and update render signature/call site.
- [ ] Run UI/visual/screenshot tests; repeat for content and remaining chrome.
- [ ] Add boundary check and update docs/roadmap.
- [ ] Run desktop UI gate, fmt, clippy and docs checks.

## Verification

- All renderers targeted use narrow structs; UI behavior/screenshots unchanged;
  existing UI tests and visual matrix pass; docs updated.
