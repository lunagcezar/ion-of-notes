# Spec 0680: Android TalkBack accessibility bridge

## Purpose and scope

Close the TalkBack/accessibility release blocker recorded by spec 0679.
eframe 0.37 rejects `accesskit` with `android-native-activity` and its
`accesskit_winit` Android adapter targets GameActivity, so the NativeActivity
build needs an independent bridge between the app's semantic UI state and
Android's accessibility framework.

## Evidence used

- Spec 0679 physical evidence: `target/android/physical/talkback-window.xml`
  showed only generic `View`/`IonContentView` nodes with no labels, roles or
  focusable app controls.
- AccessKit Android `InjectingAdapter` (`accesskit_android` 0.10 with
  `embedded-dex`) injects a `View.AccessibilityDelegate` /
  `AccessibilityNodeProvider` into any Android `View`.

## Acceptance criteria

- **Given** the Android app is running, **when** TalkBack requests the
  accessibility tree, **then** the app exposes a semantic AccessKit tree with
  named controls and roles for:
  - the page title and block editors (with block text as values),
  - sidebar page links and main navigation,
  - top-bar buttons (menu, sidebar, search, share, copy link, favorite,
    page actions, tabs),
  - the save/status region,
  - settings dialog navigation, rows, search field and close button,
  - open overlays (library, share, search, inbox, page actions, version
    history, shortcuts, new tab).
- **Given** any exposed interactive node, **then** it has a non-empty label,
  value or description (no unnamed controls) and non-empty bounds.
- **Given** TalkBack activates a sidebar page link, **then** the app switches
  to that page.
- **Given** TalkBack activates a block editor, **then** the block receives
  edit focus and the soft keyboard can open; **when** TalkBack sets the block
  value, **then** the block text updates through the normal CRDT text path.
- **Given** TalkBack activates a to-do block, **then** its checked state
  toggles and the node reports the new state.
- **Given** TalkBack opens Settings, **then** the dialog exposes named tabs,
  rows and close action; switching to General shows the Workspace identity
  rows and closing restores the page.
- **Given** the physical SM-X230 tablet with TalkBack enabled, **when**
  accessibility navigation/actions are exercised, **then** the semantic tree
  exposes named page/sidebar/block/button/status/settings nodes and activating
  controls switches pages, opens/closes dialogs, toggles a to-do, focuses a
  block and opens the soft keyboard, with evidence captured under
  `target/android/physical/`.

## Test scenarios

- `tests/accessibility.rs`:
  - `accessibility_tree_exposes_page_sidebar_blocks_buttons_and_status`
  - `accessibility_actions_select_pages_and_edit_blocks`
  - `accessibility_settings_dialog_has_named_navigation_rows_and_close`
  - `accessibility_share_and_search_overlays_are_named_and_closable`
  - `accessibility_focus_order_starts_with_dialog_then_chrome_and_page`
  - `accessibility_onboarding_and_first_run_dialogs_are_named_and_actionable`
- `tests/android.rs`: source/evidence guards for the Java host view, embedded
  AccessKit Android bridge, action queue, keyboard-request ordering, capability
  matrix and docs.
- Physical TalkBack run on `SM-X230` (`RXGL80HHHSP`) with evidence under
  `target/android/physical/` (`talkback-enabled.xml/png`,
  `talkback-status.txt`, `talkback-actions.log`,
  `talkback-instrumentation.txt`, `talkback-block-focus.png/txt`).

## Plan and task list

1. Add `accesskit_android` (embedded-dex) for Android and expose the
   `IonContentView` as the accessibility host view.
2. Build the semantic AccessKit tree and action dispatcher in
   `src/ui/accessibility.rs`.
3. Install the `InjectingAdapter` from the Android Rust entry point and wire
   activation/action handlers to egui repaint and app commands.
4. Add desktop integration tests for tree content, action dispatch, focus
   order and unnamed-control absence.
5. Rebuild the APK, enable TalkBack on the physical tablet and capture
   accessibility hierarchy/navigation/activation evidence.
6. Update docs, changelog, spec index and run the full gate.
