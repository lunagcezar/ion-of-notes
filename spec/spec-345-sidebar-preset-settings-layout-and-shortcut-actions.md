# Spec 345 - Sidebar preset settings layout, row buttons and shortcut creation

Align the Settings -> Sidebar preset area with the supplied Notion reference:
give the preview sidebar a narrower fixed width, keep its icon + title + copy
button header visible in every state, reduce the top gap, make every catalog
row a full-width button with overlaid controls, size the three-dot options
menu from its text, and fix the New page shortcut behavior while editing a
sidebar tab.

## Acceptance criteria

- Given Settings -> Sidebar, when rendered, then the preset catalog and its
  preview sit side by side with the preview occupying a narrower fixed width
  (300 px) and a moderate top gap.
- Given the Home preview or an editing preset, when rendered, then the preview
  header always shows the icon, title field and copy button. Copying Home or
  the current draft creates a new unsaved preset draft named as a copy.
- Given a saved preset row, when the user clicks any non-overlay part of the
  row, then that preset is selected for preview/editing. Clicking the
  classification selector or three-dot button affects only the overlay and
  does not select the row.
- Given the three-dot options menu, when opened, then its width is derived from
  the widest item label and stays compact instead of spanning the settings
  window.
- Given a new preset draft, when the user adds the New page shortcut from the
  sidebar editor, then the page is created and its shortcut is added to the
  draft without closing Settings or navigating to the new page.
- Given a deleted preset, when it is currently the edited draft, then the
  draft is cleared; saving a preset closes any open sidebar menu. The editor's
  Add shortcut / Add section rows and shortcut creation menu are localized.

## Test scenarios and plan

1. Add UI tests for the always-visible preview copy button, New page shortcut
   keeping Settings open, the full-row catalog button with overlay menu
   behavior and compact menu width.
2. Implement `SidebarPreset::duplicate`, copy/duplicate commands, background
   page creation for sidebar shortcuts (local and remote), the narrower
   preview layout, full-row catalog rows with overlay controls and a
   text-sized menu helper; route the remaining sidebar editor labels through
   `ui_text`.
3. Update UI guidelines, translations and docs; run UI, sidebar, i18n,
   formatting and documentation checks.

## Verification

- `SETTINGS_SIDEBAR_PREVIEW_WIDTH` is 300 px; the preview header shows icon,
  title and copy in both Home and editing states. Copy duplicates Home or the
  current draft with the localized `preset_copy_name` title.
- `cargo test --test ui sidebar_preset_preview_always_shows_icon_title_and_copy_button`,
  `adding_new_page_shortcut_keeps_sidebar_settings_open` and
  `sidebar_catalog_row_is_a_full_button_with_overlay_controls` pass, along with
  the existing sidebar preset/editor tests and `tests/i18n.rs`.
