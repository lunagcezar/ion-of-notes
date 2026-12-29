# UI guidelines - alignment, spacing and design constants

This document is the contributor and agent reference for the desktop UI
layout. It explains how the interface is aligned, how margins and padding are
chosen, and how to use, apply and create the design constants.

The source of truth for the values themselves is `src/ui/constants.rs`; this
document explains the rules around them.

## 1. Sources of truth

| Concern | Source | Rule |
| ------- | ------ | ---- |
| Layout metrics (spacing, sizes, padding, radii, font sizes) | `src/ui/constants.rs` | Use a named constant; never hardcode a layout number in a UI module. |
| Colors, text styles and theming | `src/ui/palette.rs` | Use `Palette`; colors do not belong in the constants file. |
| Icon artwork and path coordinates | `src/ui/icons.rs` | Artwork coordinates stay with the drawing functions. |
| Shared rows, popovers, labels and buttons | `src/ui/widgets.rs` | Reuse `menu_button`, `section_label`, `surface_frame`, `panel_header`, `avatar`, `picker_cell`, `primary_button` and `secondary_button`. Use `tab_button` and `action_button` in content toolbars. Use `select_section` when a dropdown has a muted section caption, with a trailing separator when another section follows. |
| Visual evidence | Reference pictures supplied with the task prompt | Compare with the supplied pictures when a surface changes. |

The constants module is private to `ui`. It contains only documentation and
`const` declarations: no functions, types or state.

## 2. The design constants

### 2.1 Base scale

`src/ui/constants.rs` starts with an even spacing scale:

```text
SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16,
SPACE_18, SPACE_20, SPACE_22, SPACE_24, SPACE_26, SPACE_28, SPACE_30, SPACE_32,
SPACE_34, SPACE_36, SPACE_38, SPACE_40, SPACE_42, SPACE_44, SPACE_46, SPACE_48,
SPACE_52, SPACE_60, SPACE_64, SPACE_70, SPACE_72, SPACE_80, SPACE_88,
SPACE_96, SPACE_120
```

Use a base token for a one-off gap or size. Use a semantic token when the value
names a component, repeats across surfaces, or would otherwise be guessed.

### 2.2 Semantic tokens

Semantic tokens alias the scale or another token:

```rust
pub(crate) const SIDEBAR_CONTENT_PADDING: f32 = SPACE_16;
pub(crate) const ROW_HEIGHT: f32 = SPACE_30;
pub(crate) const ROW_RADIUS: u8 = 6;
pub(crate) const ICON_SIZE: f32 = SPACE_16;
pub(crate) const SECTION_GAP: f32 = SPACE_18;
pub(crate) const MENU_ROW_HEIGHT: f32 = ROW_HEIGHT;
pub(crate) const SETTINGS_RAIL_PADDING_Y: f32 = SIDEBAR_CONTENT_PADDING;
pub(crate) const FONT_ROW: f32 = FONT_SMALL;
```

Shared values are declared once. In particular, the main sidebar and the
settings rail use the same `SIDEBAR_CONTENT_PADDING`, `ROW_HEIGHT`,
`ROW_RADIUS`, `ICON_SIZE` and `SECTION_GAP`.

| Shared token | Value | Used by |
| ------------ | ----- | ------- |
| `SIDEBAR_CONTENT_PADDING` | 16 | Main sidebar content and settings rail padding |
| `ROW_HEIGHT` | 30 | Sidebar rows, settings navigation rows, menu rows |
| `ROW_RADIUS` | 6 | Sidebar and settings navigation rows |
| `ICON_SIZE` | 16 | Sidebar and settings row glyphs |
| `SECTION_GAP` | 18 | Sidebar sections and settings navigation groups |
| `SECTION_LABEL_HEIGHT` | 24 | Sidebar and settings section labels |
| `FONT_ROW` | 13 | Sidebar, settings and menu row labels |
| `MENU_ROW_HEIGHT` | 30 | Menu rows |
| `SETTINGS_SEARCH_HEIGHT` | 30 | Settings rail search field |

### 2.3 Even numbers

Layout values are even so that half-values and nested arithmetic stay
predictable. The two documented exceptions are:

| Constant | Value | Why |
| -------- | ----- | --- |
| `FONT_SMALL` | `13.0` | 13 px is a common compact label size; font sizes are not layout arithmetic. `FONT_ROW` aliases it. |
| `STROKE_HAIRLINE` | `1.0` | Borders must stay crisp at 1x. `STROKE_EMPHASIS` is `2.0`. |

Ratios use a percent integer rather than a fractional constant, for example
`SWITCHER_LIST_PERCENT = 56.0` with `(value / 100.0)` at the call site.

### 2.4 How to use a constant

Prefer the semantic name. Import the module with a short alias when a file uses
several values:

```rust
use crate::ui::constants as metrics;

ui.add_space(metrics::SPACE_12);
let row = Rect::from_min_size(pos, Vec2::new(width, metrics::ROW_HEIGHT));
ui.painter().text(
    row.min + Vec2::new(metrics::ROW_LABEL_INSET, metrics::ROW_HEIGHT / 2.0),
    Align2::LEFT_CENTER,
    label,
    FontId::proportional(metrics::FONT_ROW),
    palette.text,
);
```

For one or two values, an explicit import is fine:

```rust
use crate::ui::constants::{BREADCRUMB_HEIGHT, SPACE_6};
```

`egui::Margin` and `egui::CornerRadius` take small integer types, so cast at
the call site:

```rust
Margin::same(metrics::SPACE_12 as i8)
CornerRadius::same(metrics::ROW_RADIUS)
```

### 2.5 How to create a constant

1. **Decide the category.** Base scale, shell, sidebar/settings, content page,
   blocks, popovers/menus, fonts or strokes.
2. **Choose an even value.** Prefer a base-scale value. If the value is
   component-specific, name it after the component.
3. **Name it in `SCREAMING_SNAKE_CASE`.** Prefer a semantic name
   (`SETTINGS_SEARCH_WIDTH`) over a number name (`WIDTH_268`).
4. **Add a doc comment** when the name is not self-explanatory or the token is
   shared.
5. **Use it at the call site.** Remove the old literal.
6. **Run the policy tests:**
   `cargo test --features desktop --test ui ui_constants`.
7. **Update this document** if the token is shared or changes a surface rule.

Do not add a constant for:

- colors (use `Palette`);
- icon path coordinates (use `icons.rs`);
- text content;
- a value that is genuinely data-driven (a table column ratio, a measured text
  width, a user-provided size).

### 2.6 Policy tests

`tests/ui.rs` contains two guards:

- `ui_constants_are_declaration_only_and_even` parses
  `src/ui/constants.rs`, rejects functions/types/impls, requires the shared
  semantic names, and rejects odd `f32`/`u8` values except `FONT_SMALL` and
  `STROKE_HAIRLINE`.
- `shared_sidebar_metrics_are_used_by_both_sidebars` proves the main sidebar
  and settings dialog both reference `SIDEBAR_CONTENT_PADDING`.

## 3. Alignment rules

### 3.1 Vertical centering

- Use a fixed-height container and `Layout::left_to_right(Align::Center)` for
  a row.
- When painting manually, draw text at `rect.center().y` with
  `Align2::LEFT_CENTER`, or at `rect.min + Vec2::new(inset, ROW_HEIGHT / 2.0)`.
- Do not use `horizontal_centered` for a full-height row: it allocates the
  whole available height and makes the strip taller than intended.
- Placeholder text is centered on the input box center, not on a guessed
  baseline. Give a fixed-height single-line `TextEdit` the height of its input
  rect and use `Align2::LEFT_CENTER`. Define horizontal text insets separately
  when the field reserves space for a leading or trailing control.

### 3.1.1 Icons

- Every chrome glyph comes from `egui_material_icons` with the `outline`
  feature (spec-164). Do not add a new `painter.line`/`circle` icon; add a
  `draw_*` wrapper in `src/ui/icons.rs` that selects a Material constant.
- Page icons use the curated `ICONS` catalog in `src/ui/icon_catalog.rs` and
  are stored as `icon:<name>`. `Workspace::normalize_legacy_icons` migrates
  old `shape:<name>` values when a workspace loads, so the picker and renderer
  contain only `icon:<name>`.
- Emoji, uploaded-image placeholders and title letters are text glyphs, not
  package icons; keep using `draw_glyph_centered` for them.
- Register the icon font after `set_fonts` in `ui::palette::install_fonts`, so
  a theme change cannot replace the Material family.

### 3.2 Horizontal insets

| Surface | Icon inset | Label inset | Notes |
| ------- | ---------- | ----------- | ----- |
| Main sidebar row | `ROW_ICON_INSET` (10) | `ROW_LABEL_INSET` (36) | Favorites, private tree, custom shortcuts. |
| Settings navigation row | `SETTINGS_NAV_ICON_INSET` (12) | `SETTINGS_NAV_LABEL_INSET` (38) | Rail only. |
| Section label | `SPACE_12` (12) | `SPACE_12` (12) | 24 px high; the main sidebar uses the vertical center, the shared dialog label uses a 14 px optical center. |
| Sidebar search | `SPACE_10` (10) | `SPACE_34` (34) | 34 px high. |
| Settings search | `SETTINGS_SEARCH_ICON_INSET` (8) | `SETTINGS_SEARCH_TEXT_INSET` (28) | 30 px high; width is rail minus 2 × padding. |

Keep the icon and label insets of a surface consistent. Do not mix the main
sidebar insets into the settings rail.

### 3.3 Right-aligned controls

Use `Layout::right_to_left(Align::Center)` for the trailing controls of a row
or breadcrumb. Keep the item spacing at `SPACE_4` or `SPACE_6` and reserve the
right padding explicitly with `ui.add_space(...)`.

### 3.4 Popovers and menus

- Anchor a popover to the actual control rect when one is available (the
  workspace switcher and four-point menu read their button rects from `ctx`
  temp data).
- Use `pivot(Align2::LEFT_BOTTOM)` and `fixed_pos(anchor.left(), anchor.top())`;
  `POPOVER_GAP` documents the zero gap.
- Use fixed chrome offsets for the app menu. Sidebar add and row menus open
  beside their triggering rows and scroll within the available viewport height.
  Sidebar tab menus open below their triggering tabs.
- Use `popover_frame` for roomy menus and `popover_frame_compact` for context
  popovers.
- Menu rows use `MENU_ROW_HEIGHT` (30), `MENU_ROW_RADIUS` (6), `MENU_TEXT_SIZE`
  (14) and `MENU_HINT_SIZE` (12).
- Breadcrumb menus open on hover and let a click select the page. Child menus
  anchor to their full row. Bound the menu width and truncate long labels.
  Keep the branch open while the pointer is over the trigger or any visible
  descendant. Close it after 250 ms outside the menu tree.
- Keep sidebar tabs on the shared pill treatment and gap. Give the selected
  tab an animated label and keep every tab icon visible. Include the
  keyboard shortcut in the tooltip for the first nine tabs.
- Separate shortcuts from sections with a divider in the sidebar layout editor.
  Reuse that editor for workspace presets and personal tabs. Place the preset
  catalog beside its narrow fixed-width preview (do not split the area in half)
  with a moderate top gap. Sidebar sections and shortcuts own the navigation
  contents.
- Keep the preview header's icon, title and copy button visible whether the
  preview is showing the built-in Home tab or an editable preset. The copy
  button creates an unsaved duplicate draft.
- Make each preset catalog row one full-width button that selects the preset;
  keep the classification dropdown and the three-dot options button as
  overlaid controls that intercept their own clicks. Size an options menu to
  its item text instead of the full settings width.
- Adding a New page shortcut while editing a sidebar tab creates the page and
  adds its shortcut without closing Settings or navigating away from the
  current page.
- A click on an inactive sidebar tab selects it. A click on the active tab
  opens actions. Put name and icon editing in a separate popup.
- Give sidebar page rows one action menu. Open it through the ellipsis or
  secondary click. Make the adjacent plus open the child page draft. Persist
  the child only after confirmation and open its editor after creation.
- Place preset classification selectors on catalog rows, with Home fixed
  to Default. Use the shared blue action button for New tab and Add dictionary.
- Use one vertical centerline for window controls, navigation, document tabs
  and the new-tab button. Center each icon inside its own control.
- In a picker, apply padding at the surface edge and size the filter to the
  content width. Keep a separate text inset and leave room for the clear button.

- Use the desktop autoscroll wrapper for native overflow areas. Middle click
  anchors the innermost scrollable surface. Pointer distance sets direction
  and speed. A click, Escape, or focus loss ends autoscroll.

### 3.5 Glyph and icon centering

- Center text glyphs, symbols and emoji with
  `ui::icons::draw_glyph_centered`. It uses the tight `Galley::mesh_bounds`
  center, not the font box, so letters and color emoji share one visual center.
- Do not use `painter.text(rect.center(), Align2::CENTER_CENTER, ...)` for an
  icon or emoji cell; that centers the font box and looks high/low.
- Hand-drawn icons are already center-based (`rect.center()`); pass them a
  square, centered rect. Keep the same center as the surrounding row/cell.
- The invite card is content-sized: a frame with equal padding, a horizontal
  row, and a vertical two-line block. The person icon is centered against the
  whole block. In the bottom-up sidebar layout the leading space is
  `SIDEBAR_INVITE_GAP` (the frame adds its bottom margin below the layout
  cursor), and its labels use `Label::selectable(false)` so the card behaves as
  one button.

### 3.5.1 Shared content buttons and editor controls

- Use `tab_strip` for related view switches. It gives each tab an 8 px gap
  horizontally and vertically, including when the strip wraps. Place panel
  actions in their own group at the trailing edge.
- Use `tab_button` for a tab and `tab_button_with_detail` when the label
  includes a count or other short secondary text. Tabs use 30 px targets,
  12 px horizontal and 6 px vertical padding, and pill ends with a radius
  equal to half the target height. The optional Material icon, label, and
  muted detail are vertically centered with 6 px gaps.
- Use `ButtonStyle::Primary` for the main action in a panel and
  `ButtonStyle::Small` for inline actions. These action buttons have
  8 px corner radii. Primary actions use the accent fill. Small actions
  retain a 28 px target with 8 px horizontal and 4 px vertical padding.
- Page-header actions appear when the pointer enters the icon and title
  region. Reserve the action row's height in both states to keep the title in place. Use the compact button style directly below the icon.
- Anchor block add and drag controls to the first rendered text line,
  including for headings and wrapped text. Use the laid-out line box so
  font, wrapping and container padding are reflected in the position.

### Shared identity rows, fields, and menus

- Use `identity_row` for an avatar with a name and optional secondary line.
  Center the avatar against the complete text stack, reserve an 8 px gap,
  and truncate long identity text inside the available column.
- Use `text_field` for native single-line form controls, including passwords.
  Use `input_field` for inset filters. Keep the clear control opt-in for
  picker queries, display it only for a populated field, and give the field
  at least 8 px of space from instructions or suggestions.
- Use the compact popover frame for action menus, breadcrumb levels, and
  dropdowns. Its 12 px inset leaves space around the rows. Align section
  labels with action text and reuse the shared menu row for height and
  truncation. Reveal adjacent submenus on pointer hover, keeping them
  reachable from the parent row and using the native viewport fallback.
- Use `dropdown_button` and `select_popup` for dropdown controls. The
  button includes a centered trailing chevron. Use regular menu rows for
  selection and reserve checkbox rows for multiple-selection controls.
  Use the shared `checkbox` control so the checkbox box and label ink share
  one vertical centerline; keep the whole label clickable. Use
  `select_option_with_detail` when an option needs a muted description; keep
  the description, title and checkmark inside the same clickable row.
- Anchor picker tabs to one trigger and size the popup to the active
  contents. Bound long grids with a scroll area and let short tabs shrink.
- Animate the sidebar and side peek using the shared pane duration. Keep
  the sliding pane at its natural width and clip it to the visible area.
- Translate desktop copy using stable catalog keys or `i18n::ui_text` for
  static labels shared with the settings search catalog. Match settings
  searches against the selected locale and the canonical English text.
- Give full emoji and icon rows the scroll container's usable width. Keep
  the grid gaps constant and separate icon art dimensions from hit widths.
- Align database views and their dividers with the document column. Clip
  overwide content at the column edge and keep the cover full bleed.
- Place the heading rail at the title's top edge and clamp it to the top of
  the scroll viewport as the title moves offscreen. Marker widths encode the
  heading level, and selecting a heading scrolls within the current page.
- In sidebar customization, show shortcut rows above section definitions.
  Display the section's live entries in browse mode, respecting its limit.

### 3.6 Block selection toolbar

- The toolbar is one row inside a `POPOVER_RADIUS` frame. A text selection
  shows a type control, inline format buttons, a divider, then action icons; a
  page-level block selection shows the type control and actions but no inline
  format buttons, because bold/italic and friends belong to selected
  characters while heading/list hierarchy belongs to the whole block
  (spec-163). It uses `SELECTION_TOOLBAR_HEIGHT`, `SELECTION_BUTTON_SIZE`,
  `SELECTION_TYPE_WIDTH` and `SELECTION_TOOLBAR_GAP`.
- Text selections place it under the selected text; page-level selections
  place it beside the selected rows. Both variants flip to the other side when
  the estimated `SELECTION_TOOLBAR_WIDTH` would leave the viewport.
- Anchor a text toolbar to the stored caret/selection rect
  (`block_text_anchor`), never to the toolbar's own previous rectangle — that
  makes it walk away after losing focus.
- The expanded type menu uses `BLOCK_TYPE_MENU_WIDTH`, `MENU_ROW_HEIGHT` and
  `BLOCK_TYPE_MENU_MAX_HEIGHT` with a vertical scroll area; the active kind gets
  a check mark and the menu closes after a choice.
- One panel is open at a time (`BlockToolbarPanel`: Type, Color, Link, Comment,
  React, More). Panels use the shared `block_toolbar_panel` area id, a
  `POPOVER_RADIUS` frame and close on an outside click or `Esc`.
- The color panel shows the `TEXT_COLOR_NAMES` swatches; the link panel lists
  recent pages with their real page icons; the comment composer uses the
  paperclip, person and Send controls; the reaction panel reuses
  `ui::emoji_picker::emoji_grid`.
- Keep every action in a `Command`; the toolbar never mutates the document.

## 4. Surface metrics

### 4.1 Shell and tab strip

| Element | Token | Value |
| ------- | ----- | ----- |
| Title bar height | `TITLE_BAR_HEIGHT` | 36 |
| Sidebar width | `SIDEBAR_WIDTH` | 266 |
| Compact app bar | `APP_BAR_COMPACT_WIDTH` | 92 |
| Title button | `TITLE_BUTTON_SIZE` | 26 |
| Window control width | `WINDOW_CONTROL_WIDTH` | 38 |
| Tab | `TAB_WIDTH` × `TAB_HEIGHT` | 190 × 28 |
| Tab radius | `TAB_RADIUS` | 6 |
| Tab icon | `TAB_ICON_INSET`, `TAB_ICON_Y` | 10, 6 |
| Tab label inset | `TAB_LABEL_INSET` | 34 |
| Tab close | `TAB_CLOSE_SIZE`, `TAB_CLOSE_INSET` | 18, 14 |
| Tab gap | `TAB_GAP` | 6 |

### 4.2 Main sidebar

| Element | Token | Value |
| ------- | ----- | ----- |
| Content padding | `SIDEBAR_CONTENT_PADDING` | 16 |
| Search height | `SIDEBAR_SEARCH_HEIGHT` | 34 |
| Row height | `ROW_HEIGHT` | 30 |
| Row radius | `ROW_RADIUS` | 6 |
| Icon size | `ICON_SIZE` | 16 |
| Section gap | `SECTION_GAP` | 18 |
| Section label height | `SECTION_LABEL_HEIGHT` | 24 |
| Account row | `SIDEBAR_ACCOUNT_HEIGHT` | 40 |
| Done button | `SIDEBAR_DONE_HEIGHT` | 32 |
| Customize row | `SIDEBAR_CUSTOMIZE_HEIGHT` | 28 |
| Shortcut row | `SIDEBAR_SHORTCUT_HEIGHT` | 28 |
| Bottom reserve | `SIDEBAR_BOTTOM_RESERVE` | 160 |

### 4.3 Settings dialog

| Element | Token | Value |
| ------- | ----- | ----- |
| Rail width | `SETTINGS_RAIL_WIDTH` | 300 |
| Dialog inset | `DIALOG_INSET` | 40 |
| Dialog radius | `DIALOG_RADIUS` | 10 |
| Rail padding | `SETTINGS_RAIL_PADDING_Y` | 16 |
| Rail search | `SETTINGS_SEARCH_WIDTH` × `SETTINGS_SEARCH_HEIGHT` | 268 × 30 |
| Content padding | `SETTINGS_CONTENT_PADDING` | 24 |
| Content minimum width | `SETTINGS_CONTENT_MIN_WIDTH` | 320 |
| Close control | `SETTINGS_CLOSE_SIZE` | 28 |
| Close inset | `SETTINGS_PADDING` + `SETTINGS_CLOSE_INSET` | 20 + 42 |
| Dialog min/max width | `SETTINGS_MIN_WIDTH`, `SETTINGS_MAX_WIDTH` | 720, 1200 |
| Dialog min/max height | `SETTINGS_MIN_HEIGHT`, `SETTINGS_MAX_HEIGHT` | 420, 720 |

The rail background spans the full dialog height and uses the dialog radius on
its left corners. The scrollbar sits on the rail border; the content pane's
scrollbar sits on the dialog border. Do not add an extra right margin for a
scrollbar.

### 4.4 Breadcrumb and content page

| Element | Token | Value |
| ------- | ----- | ----- |
| Breadcrumb height | `BREADCRUMB_HEIGHT` | 38 |
| Breadcrumb padding | `BREADCRUMB_PADDING` | 16 |
| Breadcrumb gap | `BREADCRUMB_GAP` | 6 |
| Breadcrumb icon | `BREADCRUMB_ICON_SIZE` | 16 |
| Breadcrumb action | `BREADCRUMB_ACTION_SIZE` × `BREADCRUMB_ACTION_HEIGHT` | 32 × 30 |
| Side margin | `CONTENT_SIDE_MARGIN` | 96 |
| Column min/max | `CONTENT_COLUMN_MIN`, `CONTENT_COLUMN_MAX` | 360, 708 |
| Gutter | `CONTENT_GUTTER` | 48 |
| Top/bottom space | `CONTENT_TOP_SPACE`, `CONTENT_BOTTOM_SPACE` | 88, 80 |
| Page icon | `PAGE_ICON_SIZE` | 72 |
| Page title | `FONT_PAGE_TITLE` | 44 |
| Page icon to action spacing | `PAGE_ICON_ACTION_GAP` | 6 |

### 4.5 Blocks

| Element | Token | Value |
| ------- | ----- | ----- |
| Row height | `BLOCK_ROW_HEIGHT` | 30 |
| Control | `BLOCK_CONTROL_WIDTH` × `BLOCK_CONTROL_HEIGHT` | 22 × 22 |
| Control gap | `BLOCK_CONTROL_GAP` | 4 |
| Block gap | `BLOCK_GAP` | 14 |
| Heading gap | `BLOCK_HEADING_GAP` | 22 |
| Body/small text | `BLOCK_BODY_SIZE`, `BLOCK_SMALL_SIZE` | 16, 14 |
| Callout/code padding | `BLOCK_CALLOUT_PADDING`, `BLOCK_CODE_PADDING` | 12, 12 |
| Divider height | `BLOCK_DIVIDER_HEIGHT` | 14 |
| Selection toolbar height | `SELECTION_TOOLBAR_HEIGHT` | 36 |
| Selection toolbar estimate | `SELECTION_TOOLBAR_WIDTH` | 392 |
| Selection button | `SELECTION_BUTTON_SIZE` | 28 |
| Selection type control | `SELECTION_TYPE_WIDTH` | 132 |
| Selection gap | `SELECTION_TOOLBAR_GAP` | 10 |
| Type menu width/height | `BLOCK_TYPE_MENU_WIDTH`, `BLOCK_TYPE_MENU_MAX_HEIGHT` | 248, 420 |

### 4.6 Fonts and strokes

| Token | Value | Use |
| ----- | ----- | --- |
| `FONT_MICRO` | 10 | Tiny hints and badges. |
| `FONT_CAPTION` | 12 | Section labels, secondary text. |
| `FONT_SMALL` / `FONT_ROW` | 13 | Compact row labels. |
| `FONT_BODY` | 14 | Body and menu labels. |
| `FONT_SUBTITLE` | 18 | Dialog subtitles. |
| `FONT_TITLE` | 28 | Settings/page section titles. |
| `FONT_PAGE_TITLE` | 44 | Page title. |
| `STROKE_HAIRLINE` | 1 | Borders and separators. |
| `STROKE_EMPHASIS` | 2 | Selected/drag outlines. |

### 4.7 Pickers, avatars, dialogs, library and database

| Element | Token | Value |
| ------- | ----- | ----- |
| Picker dialog | `PICKER_DIALOG_WIDTH` x `PICKER_DIALOG_HEIGHT` | 404 x 344 |
| Picker padding | `PICKER_DIALOG_PADDING` | 12 |
| Picker cell | Available grid width per column x `PICKER_CELL_HEIGHT` | Flexible x 30 |
| Picker cell gap | `PICKER_CELL_GAP` | 2 |
| Picker emoji | `PICKER_EMOJI_SIZE` | 20 |
| Picker icon inset | `PICKER_ICON_INSET` | 6 |
| Template icon well | `TEMPLATE_ICON_WELL` | 28 |
| Avatar | `AVATAR_SIZE`, `AVATAR_RADIUS` | 28, 14 |
| Dialog size | `WORKSPACE_DIALOG_*`, `TEMPLATE_DIALOG_*`, `HELP_DIALOG_*`, `ONBOARDING_DIALOG_*`, `PAGE_ACTIONS_*`, `VERSION_DIALOG_*`, `SHARE_DIALOG_*`, `INBOX_WIDTH` | per dialog |
| Dialog padding | `DIALOG_PADDING`, `DIALOG_WIDE_PADDING` | 12, 16 |
| Library row | `LIBRARY_ROW_HEIGHT` | 34 |
| Database row/cell | `DATABASE_ROW_HEIGHT`, `DATABASE_CELL_HEIGHT` | 28, 20 |
| Toolbar panels | `TOOLBAR_*_PANEL_WIDTH/HEIGHT` | per panel |

## 5. Checklist for a UI change

- [ ] Is every new layout value a named constant from
      `src/ui/constants.rs`?
- [ ] Does a shared value already exist (`ROW_HEIGHT`, `SIDEBAR_CONTENT_PADDING`,
      `SECTION_GAP`, `ICON_SIZE`, `FONT_ROW`)?
- [ ] Is the value even, or is it a documented `FONT_SMALL`/`STROKE_HAIRLINE`
      exception?
- [ ] Is the row vertically centered with `Align2::LEFT_CENTER` or
      `ROW_HEIGHT / 2.0`?
- [ ] Are the icon and label insets correct for this surface?
- [ ] Is the popover anchored to the control rect?
- [ ] Does the scrollbar sit on the container border without an extra margin?
- [ ] Did `cargo test --features desktop --test ui ui_constants` pass?
- [ ] Did `cargo fmt`, clippy and the full quality gate pass?
- [ ] Did you compare a fresh `--screenshot` with the reference pictures?

## 6. Component contracts

Desktop Tab traversal visits the sidebar before the document strip. Window
controls remain available to the pointer and platform shortcuts. An expandable
sidebar row registers the page, disclosure, add and more actions in that
order. Independent focus targets keep their own outline and accessible name.

Use the active palette for text, background and interaction states. Typography,
padding and gaps come from the named roles and tokens in the shared component
implementation. Keep labels localized at the call site. Test long labels in
Portuguese and Esperanto, at a narrow viewport and an increased pixel scale.
If a constrained row elides visible text, keep its full accessible name.

| Family | Shared implementation and layout | Interaction and accessibility |
| --- | --- | --- |
| Actions | `action_button` uses the action radius, variant-specific height and padding, and `BUTTON_CONTENT_GAP` between icon, label and detail. Use the content or small variant where space is limited. | Use the palette for hover, focus, press and disabled feedback. Enter and Space activate focused actions. Disabled actions retain their names and report their disabled state. |
| Icon actions | `labeled_icon_button` centers the glyph in the surface's named hit area and uses the same control state styling. | The localized tooltip and accessible name describe the action. Provide the label even when the glyph is familiar. |
| Tabs | Use `tab_strip` with `tab_button` or `tab_button_with_detail`. The strip supplies `TAB_BUTTON_GAP`. The pill uses the tab height and padding tokens. | Expose selection and the full label when collapsed to an icon. Keep counts and icon spacing consistent. Focus and selection remain distinguishable. |
| Menus and selects | Use `menu_popup`, `menu_button` and the shared select helpers. Keep consistent surface inset and row spacing between choices, section labels and nested menus. | Anchor to the trigger and keep the active path within the viewport. Menu actions retain focus and selection feedback. On Escape, return focus to the invoking control where the surface owns dismissal. |
| Popovers | Use `popover_frame` and named widths. Place the popup near its trigger and limit its bounds to the viewport. | Keep controls reachable after resize. Define how a click outside and Escape dismiss the current surface, including nested menus. |
| Dialogs | Use `form_dialog` and `panel_header` for shared framing and insets. Let content scroll within the surface at small heights. | Give the dialog a title and clear dismiss action. Keep the primary and cancel actions reachable with the keyboard. |
| Fields | Use `text_field`, `form_field`, `credential_field` and `setting_row`. Use `input_field` for compact search or filtering. | Provide a label. Show a clear button only for fields with an explicit clear action. Give that action a localized accessible name and restore field focus after clearing. |
| Navigation rows | Use the shared page icon and navigation label helpers with `ROW_HEIGHT` and named insets. | Allow titles to truncate before trailing actions. Report the full row name, selection or disclosure state as applicable. Give separate row actions their own names. |
| Empty states | Use the surface's standard text and spacing roles. Say what is empty and include an action when one is available. | Keep instructions localized and visible without hover. Preserve a meaningful accessible name for any action. |
| Failure states | Use the shared recovery surface with palette danger text, a concise failure description and a visible recovery action when one exists. | Preserve the user's document context and make retry or export actions accessible. Allow messages to wrap and remain readable at narrow widths. |
| Progress | Use the shared save and transition status presentation and label the operation. | Keep the status readable without relying on color or animation. For delayed transitions, expose the available actions and preserve the distinction between waiting and failure. |

Verify shared controls in the component gallery. Use the headless matrix for
position, clipping, accessible names and interaction. Use the native captures
for rendering and visual comparison with the evidence inventory.

## 7. Related documents

- `spec/spec-0072-centralized-ui-metrics.md` - the spec that introduced the
  constants module.
- `docs/architecture.md` - where `ui/constants.rs` sits in the module tree.
- `docs/requirements.md` - NFR-06 (colors, fonts and layout metrics).
- `src/ui/constants.rs` - the executable source of truth.
- `src/ui/palette.rs` - colors, text styles and theming.
- `src/ui/widgets.rs` - shared row, popover, surface, header, avatar, picker
  cell and button primitives.

## Comment surfaces (spec-182)

Comment and discussion layout uses the semantic tokens
`COMMENT_POPOVER_WIDTH`, `COMMENT_POPOVER_MAX_HEIGHT`,
`COMMENT_POPOVER_SCREEN_RESERVE_X`, `COMMENT_POPOVER_SCREEN_RESERVE_Y`,
`COMMENT_MENTION_MENU_WIDTH`, `COMMENT_REACTION_MENU_WIDTH`,
`COMMENT_REACTION_GRID_HEIGHT`, `COMMENT_COMPOSER_MIN_WIDTH`,
`DISCUSSION_PANEL_WIDTH`, `DISCUSSION_LIST_RESERVE` and
`DISCUSSION_LIST_MIN_HEIGHT`. Do not reuse `TOOLBAR_COMMENT_PANEL_WIDTH` for
the block popup: it names a different surface.

Every comment surface (`PageBody`, `Discussion`, `BlockThread`) uses the shared
`render_comment_rows`, `render_comment_composer` and `panel_header`; only the
container and scroll policy vary. The composer context is typed, so no
`page_id: ""` sentinel is used.


Use component width tokens for page action menus and settings forms. Apply
the shared form inset before clamping to the viewport. Error text and icons
use the active theme's danger color.


Use the shared control module for action buttons and menu rows. For an
icon-only action with a name, use the labeled icon button so the tooltip and
accessible name agree. The shared controls define focus, hover, pressed
feedback, and disabled styling.


Modal forms use the shared form dialog for viewport width and framing.
Ordinary floating windows use the shared outside-click predicate.
Nested surfaces can retain their own interaction boundary.


Use shared settings rows for labels and controls. Use the labeled form field
for standard editable values and the credential field for masked values.
The compact search field takes an explicit clear-action setting.


Use shared page navigation components for document icons, constrained labels,
and accessible row names. The navigation surface remains responsible for
expand, open, and context actions.


The Library disclosure exposes its current expansion state and a matching
accessible name. Desktop interaction tests exercise the accessibility action
at two viewport widths through the normal frame loop.

Shared tabs expose their full accessible name and selected state, including
when an animated tab displays only its icon. Enter and Space activate the
focused tab. A clearable field gives its clear action a localized name and
returns keyboard focus to the field after activation.

### Visual regression matrix

The desktop layout test exercises Share positioning with long page and
workspace labels at 760, 1024 and 1500 logical pixels. Cases pair light and
dark themes, English, Brazilian Portuguese and Esperanto, three pixel
scales, both sidebar states and locked and editable pages.

Run the native screenshot matrix on a graphical host with the environment
variable ION_OF_NOTES_VISUAL_MATRIX set to 1 and the following command.

    cargo test --test screenshot capture_native_desktop_visual_matrix

The built binary writes under target/visual-matrix in a directory named for
the test process. The cases cover an empty editor block, General settings,
the icon picker and sidebar customization. The native smoke check validates
PNG dimensions and content. The layout test owns geometry assertions.
Connectivity-specific behavior remains covered by the loopback and session
integration tests.


## Development component gallery

The debug desktop can show buttons, navigation, tabs, fields, settings
rows, menus, a modal and save-status examples using the shared widgets.

```powershell
$env:ION_OF_NOTES_SHOW = 'component-gallery'
cargo run
```

Use the theme tabs to compare light and dark. Set `ION_OF_NOTES_LOCALE`
before launch to preview supported translations on the shared strings.
Use Tab and Enter to verify focus and activation and move the pointer
over controls to compare hover and pressed styles. The gallery edits its
own demonstration state in a temporary workspace.

The existing `--screenshot <path>` option can capture the gallery when
launched from a debug build. Launch the app without the gallery setting
to open the normal workspace.


The headless visual matrix checks document headings, sidebar rows, menu
items and accessible settings navigation across multiple locales and
pixel scales. Icon-only actions need an accessible name even when their
tooltip is visible only on hover. Settings navigation exposes named tabs
and reports the active tab through the accessibility tree.

The opt-in native matrix captures editor, picker, People, Server and
sidebar settings surfaces, plus the gallery in debug builds.

```powershell
$env:ION_OF_NOTES_VISUAL_MATRIX = '1'
cargo test --locked --test screenshot capture_native_desktop_visual_matrix
```
