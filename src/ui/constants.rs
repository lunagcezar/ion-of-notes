//! Central layout metrics for the desktop UI.
//!
//! Every value is a logical point. Spacing, sizes, padding, radii and font
//! sizes use even numbers so layout arithmetic stays predictable, with two
//! documented exceptions: the 13 px `FONT_SMALL` label token and the 1 px
//! `STROKE_HAIRLINE`. Colors live in `palette.rs`; icon artwork coordinates
//! stay with `icons.rs`. This module contains only constants: no functions,
//! types or state.

// ---- Base scale -----------------------------------------------------------

pub(crate) const SPACE_2: f32 = 2.0;
pub(crate) const SPACE_4: f32 = 4.0;
pub(crate) const SPACE_6: f32 = 6.0;
pub(crate) const SPACE_8: f32 = 8.0;
pub(crate) const SPACE_10: f32 = 10.0;
pub(crate) const SPACE_12: f32 = 12.0;
pub(crate) const SPACE_14: f32 = 14.0;
pub(crate) const SPACE_16: f32 = 16.0;
pub(crate) const SPACE_18: f32 = 18.0;
pub(crate) const SPACE_20: f32 = 20.0;
pub(crate) const SPACE_22: f32 = 22.0;
pub(crate) const SPACE_24: f32 = 24.0;
pub(crate) const SPACE_26: f32 = 26.0;
pub(crate) const SPACE_28: f32 = 28.0;
pub(crate) const SPACE_30: f32 = 30.0;
pub(crate) const SPACE_32: f32 = 32.0;
pub(crate) const SPACE_34: f32 = 34.0;
pub(crate) const SPACE_36: f32 = 36.0;
pub(crate) const SPACE_38: f32 = 38.0;
pub(crate) const SPACE_40: f32 = 40.0;
pub(crate) const SPACE_42: f32 = 42.0;
pub(crate) const SPACE_44: f32 = 44.0;
pub(crate) const SPACE_46: f32 = 46.0;
pub(crate) const SPACE_48: f32 = 48.0;
pub(crate) const SPACE_52: f32 = 52.0;
pub(crate) const SPACE_60: f32 = 60.0;
pub(crate) const SPACE_64: f32 = 64.0;
pub(crate) const SPACE_70: f32 = 70.0;
pub(crate) const SPACE_72: f32 = 72.0;
pub(crate) const SPACE_80: f32 = 80.0;
pub(crate) const SPACE_88: f32 = 88.0;
pub(crate) const SPACE_96: f32 = 96.0;
pub(crate) const SPACE_120: f32 = 120.0;

// ---- Shell / window chrome ------------------------------------------------

pub(crate) const TITLE_BAR_HEIGHT: f32 = SPACE_36;
pub(crate) const SIDEBAR_WIDTH: f32 = 266.0;
pub(crate) const APP_BAR_COMPACT_WIDTH: f32 = 92.0;
pub(crate) const TITLE_BUTTON_SIZE: f32 = SPACE_26;
pub(crate) const WINDOW_CONTROL_WIDTH: f32 = SPACE_38;
pub(crate) const TAB_WIDTH: f32 = 190.0;
pub(crate) const TAB_HEIGHT: f32 = SPACE_28;
pub(crate) const TAB_RADIUS: u8 = 6;
pub(crate) const TAB_ICON_INSET: f32 = SPACE_10;
pub(crate) const TAB_LABEL_INSET: f32 = SPACE_34;
pub(crate) const TAB_CLOSE_SIZE: f32 = SPACE_18;
pub(crate) const TAB_CLOSE_INSET: f32 = SPACE_14;
pub(crate) const TAB_GAP: f32 = SPACE_6;
pub(crate) const BADGE_SIZE: f32 = SPACE_12;
pub(crate) const BADGE_OFFSET: f32 = SPACE_6;
pub(crate) const BADGE_RADIUS: f32 = SPACE_6;
pub(crate) const SHOW_EXTRAS_MIN_WIDTH: f32 = 150.0;

// ---- Sidebar and settings rail -------------------------------------------

/// Content inset shared by the main sidebar and the settings navigation rail.
pub(crate) const SIDEBAR_CONTENT_PADDING: f32 = SPACE_16;
/// Height shared by sidebar rows and settings navigation rows.
pub(crate) const ROW_HEIGHT: f32 = SPACE_30;
/// Corner radius shared by sidebar rows and settings navigation rows.
pub(crate) const ROW_RADIUS: u8 = 6;
/// Glyph box shared by sidebar and settings navigation rows.
pub(crate) const ICON_SIZE: f32 = SPACE_16;
/// Gap between sidebar sections and between settings navigation groups.
pub(crate) const SECTION_GAP: f32 = SPACE_18;
/// Height of a sidebar / settings section label.
pub(crate) const SECTION_LABEL_HEIGHT: f32 = SPACE_24;
/// Glyph inset inside a sidebar row.
pub(crate) const ROW_ICON_INSET: f32 = SPACE_10;
/// Label inset inside a sidebar row.
pub(crate) const ROW_LABEL_INSET: f32 = SPACE_36;
/// Glyph inset inside a settings navigation row.
pub(crate) const SETTINGS_NAV_ICON_INSET: f32 = SPACE_12;
/// Label inset inside a settings navigation row.
pub(crate) const SETTINGS_NAV_LABEL_INSET: f32 = SPACE_38;
/// Gap between the settings rail search and the navigation list.
pub(crate) const SETTINGS_NAV_GAP: f32 = SPACE_14;
/// Gap between paired settings columns such as the sidebar tab list and preview.
pub(crate) const SETTINGS_SIDEBAR_PREVIEW_GAP: f32 = SPACE_16;
/// Width of the read-only/editable sidebar preview beside the preset catalog.
pub(crate) const SETTINGS_SIDEBAR_PREVIEW_WIDTH: f32 = 300.0;
/// Height of one clickable sidebar preset row in settings.
pub(crate) const SIDEBAR_PRESET_ROW_HEIGHT: f32 = SPACE_36;
pub(crate) const SERVER_FORM_FIELD_WIDTH: f32 = 360.0;
pub(crate) const SETTINGS_CONTROL_PAD_Y: f32 = SPACE_6;
pub(crate) const SETTINGS_CONTROL_WIDTH: f32 = 180.0;
/// Height of the sidebar search field.
pub(crate) const SIDEBAR_SEARCH_HEIGHT: f32 = SPACE_34;
/// Height of the settings rail search field.
pub(crate) const SETTINGS_SEARCH_HEIGHT: f32 = ROW_HEIGHT;
/// Height of the sidebar account row.
pub(crate) const SIDEBAR_ACCOUNT_HEIGHT: f32 = SPACE_40;
/// Height of the customize "Done" button.
pub(crate) const SIDEBAR_DONE_HEIGHT: f32 = SPACE_32;
/// Height of the customize-sidebar row.
pub(crate) const SIDEBAR_CUSTOMIZE_HEIGHT: f32 = SPACE_28;
/// Height of a shortcut row inside a custom sidebar section.
pub(crate) const SIDEBAR_SHORTCUT_HEIGHT: f32 = SPACE_28;
/// Width reserved on the right of the account row for Help and the grid menu.
pub(crate) const SIDEBAR_ACCOUNT_ACTIONS_WIDTH: f32 = SPACE_52;
/// Minimum height of the scrolling sidebar list.
pub(crate) const SIDEBAR_MIN_SCROLL_HEIGHT: f32 = SPACE_120;
/// Space reserved below the scrolling sidebar list for the fixed bottom group.
pub(crate) const SIDEBAR_BOTTOM_RESERVE: f32 = 160.0;
/// Leading space before the invite card in the bottom-up group. The frame's
/// bottom margin is added below the layout cursor, so this is larger than the
/// visible 8–12 px gap.
pub(crate) const SIDEBAR_INVITE_GAP: f32 = SPACE_24;

// ---- Settings dialog ------------------------------------------------------

pub(crate) const SETTINGS_RAIL_WIDTH: f32 = 300.0;
pub(crate) const SETTINGS_PADDING: f32 = SPACE_20;
pub(crate) const SETTINGS_RAIL_PADDING_Y: f32 = SIDEBAR_CONTENT_PADDING;
pub(crate) const SETTINGS_CONTENT_PADDING: f32 = SPACE_24;
pub(crate) const SETTINGS_SEARCH_WIDTH: f32 = SETTINGS_RAIL_WIDTH - 2.0 * SIDEBAR_CONTENT_PADDING;
pub(crate) const SETTINGS_SEARCH_ICON_INSET: f32 = SPACE_8;
pub(crate) const SETTINGS_SEARCH_TEXT_INSET: f32 = SPACE_28;
pub(crate) const SETTINGS_CONTENT_MIN_WIDTH: f32 = 320.0;
pub(crate) const SETTINGS_CLOSE_SIZE: f32 = SPACE_28;
pub(crate) const SETTINGS_CLOSE_INSET: f32 = SPACE_42;
pub(crate) const SETTINGS_MIN_WIDTH: f32 = 720.0;
pub(crate) const SETTINGS_MAX_WIDTH: f32 = 1200.0;
pub(crate) const SETTINGS_MIN_HEIGHT: f32 = 420.0;
pub(crate) const SETTINGS_MAX_HEIGHT: f32 = 720.0;
pub(crate) const DIALOG_RADIUS: u8 = 10;
pub(crate) const FORM_DIALOG_INSET: f32 = SPACE_24;
pub(crate) const ACCOUNT_CONFIRMATION_WIDTH: f32 = 360.0;
pub(crate) const DICTIONARY_DIALOG_WIDTH: f32 = 420.0;
pub(crate) const DICTIONARY_PICKER_MAX_HEIGHT: f32 = 320.0;
pub(crate) const DIALOG_INSET: f32 = 40.0;

// ---- Content page and breadcrumbs ----------------------------------------

pub(crate) const SMALL_BUTTON_HEIGHT: f32 = SPACE_28;
pub(crate) const SMALL_BUTTON_PAD_X: f32 = SPACE_8;
pub(crate) const SMALL_BUTTON_PAD_Y: f32 = SPACE_4;
pub(crate) const SMALL_BUTTON_ICON: f32 = SPACE_14;
pub(crate) const WORKSPACE_EMOJI_PICKER_WIDTH: f32 = 344.0;
pub(crate) const WORKSPACE_EMOJI_PICKER_HEIGHT: f32 = 224.0;
pub(crate) const TAB_BUTTON_HEIGHT: f32 = SPACE_30;
pub(crate) const TAB_BUTTON_PAD_X: f32 = SPACE_12;
pub(crate) const TAB_BUTTON_PAD_Y: f32 = SPACE_6;
pub(crate) const TAB_BUTTON_GAP: f32 = SPACE_8;
pub(crate) const BUTTON_CONTENT_GAP: f32 = SPACE_6;
/// Gap and shared height used when buttons are arranged as a group.
pub(crate) const BUTTON_GROUP_GAP: f32 = SPACE_8;
pub(crate) const BUTTON_GROUP_HEIGHT: f32 = TAB_BUTTON_HEIGHT;
pub(crate) const ACTION_BUTTON_RADIUS: u8 = 8;
pub(crate) const PEOPLE_ACTION_WIDTH: f32 = 160.0;
pub(crate) const PEOPLE_DIALOG_WIDTH: f32 = 420.0;
pub(crate) const PEOPLE_SEARCH_WIDTH: f32 = 200.0;
pub(crate) const BREADCRUMB_HEIGHT: f32 = SPACE_38;
pub(crate) const BREADCRUMB_GAP: f32 = SPACE_6;
pub(crate) const BREADCRUMB_PADDING: f32 = SPACE_16;
pub(crate) const BREADCRUMB_ICON_SIZE: f32 = SPACE_16;
pub(crate) const BREADCRUMB_LABEL_MAX_WIDTH: f32 = 176.0;
pub(crate) const BREADCRUMB_ACTION_SIZE: f32 = SPACE_32;
pub(crate) const BREADCRUMB_ACTION_HEIGHT: f32 = SPACE_30;
pub(crate) const BREADCRUMB_ACTION_GAP: f32 = SPACE_8;
pub(crate) const CONTENT_SIDE_MARGIN: f32 = SPACE_96;
pub(crate) const CONTENT_COLUMN_MIN: f32 = 360.0;
pub(crate) const CONTENT_COLUMN_MAX: f32 = 708.0;
pub(crate) const CONTENT_GUTTER: f32 = SPACE_48;
pub(crate) const CONTENT_TOP_SPACE: f32 = SPACE_88;
pub(crate) const CONTENT_BOTTOM_SPACE: f32 = SPACE_80;
pub(crate) const PAGE_ICON_SIZE: f32 = SPACE_72;
/// Page cover strip height (spec-170).
pub(crate) const PAGE_COVER_HEIGHT: f32 = 260.0;
pub(crate) const PAGE_ICON_ACTION_GAP: f32 = SPACE_6;
pub(crate) const PAGE_TITLE_BOTTOM: f32 = SPACE_16;
pub(crate) const PAGE_DISCUSSION_GAP: f32 = SPACE_26;

// ---- Blocks ---------------------------------------------------------------

pub(crate) const BLOCK_ROW_HEIGHT: f32 = SPACE_30;
pub(crate) const BLOCK_CONTROL_WIDTH: f32 = SPACE_22;
pub(crate) const BLOCK_CONTROL_HEIGHT: f32 = SPACE_22;
pub(crate) const BLOCK_CONTROL_GAP: f32 = SPACE_4;
pub(crate) const BLOCK_GAP: f32 = SPACE_14;
pub(crate) const BLOCK_HEADING_GAP: f32 = SPACE_22;
pub(crate) const BLOCK_BODY_SIZE: f32 = SPACE_16;
pub(crate) const BLOCK_SMALL_SIZE: f32 = SPACE_14;
pub(crate) const BLOCK_MONO_SIZE: f32 = SPACE_14;
pub(crate) const BLOCK_CALLOUT_PADDING: f32 = SPACE_12;
pub(crate) const BLOCK_CODE_PADDING: f32 = SPACE_12;
pub(crate) const BLOCK_BULLET_SIZE: f32 = SPACE_6;
pub(crate) const BLOCK_TODO_SIZE: f32 = SPACE_18;
pub(crate) const BLOCK_DIVIDER_HEIGHT: f32 = SPACE_14;
pub(crate) const BLOCK_DRAG_OVER: f32 = SPACE_10;
pub(crate) const DRAG_GHOST_MIN_WIDTH: f32 = 220.0;
pub(crate) const DRAG_GHOST_MAX_WIDTH: f32 = 420.0;
/// Height of the floating block-selection toolbar (spec-157).
pub(crate) const SELECTION_TOOLBAR_HEIGHT: f32 = SPACE_36;
/// Gap between the selection and the toolbar, and between toolbar groups.
pub(crate) const SELECTION_TOOLBAR_GAP: f32 = SPACE_10;
/// Square hit target for one toolbar button.
pub(crate) const SELECTION_BUTTON_SIZE: f32 = SPACE_28;
/// Width reserved for the block-type control.
pub(crate) const SELECTION_TYPE_WIDTH: f32 = 132.0;
/// Width of the expanded block-type menu.
pub(crate) const BLOCK_TYPE_MENU_WIDTH: f32 = 248.0;
/// Maximum height of the scrolling block-type menu.
pub(crate) const BLOCK_TYPE_MENU_MAX_HEIGHT: f32 = 420.0;

// ---- Popovers, menus and shared rows -------------------------------------

pub(crate) const POPOVER_RADIUS: u8 = 8;
pub(crate) const PANE_SLIDE: std::time::Duration = std::time::Duration::from_millis(180);
pub(crate) const POPOVER_PADDING: f32 = SPACE_12;
pub(crate) const POPOVER_GAP: f32 = 0.0;
pub(crate) const APP_MENU_WIDTH: f32 = 430.0;
pub(crate) const APP_MENU_LABEL_WIDTH: f32 = 150.0;
pub(crate) const APP_MENU_HINT_WIDTH: f32 = 250.0;
pub(crate) const COMPOSE_MENU_LEFT: f32 = 150.0;
pub(crate) const COMPOSE_MENU_TOP: f32 = 42.0;
pub(crate) const COMPOSE_MENU_WIDTH: f32 = 230.0;
pub(crate) const PAGE_ROW_MENU_WIDTH: f32 = 220.0;
pub(crate) const LANDING_PAGE_MENU_WIDTH: f32 = 260.0;
pub(crate) const POPOVER_WORKSPACE_WIDTH: f32 = 250.0;
pub(crate) const POPOVER_GRID_WIDTH: f32 = 180.0;
pub(crate) const POPOVER_SIDEBAR_WIDTH: f32 = 260.0;
pub(crate) const SIDEBAR_MENU_SHORTCUT_Y: f32 = 300.0;
pub(crate) const SIDEBAR_MENU_SECTION_Y: f32 = 420.0;
pub(crate) const SIDEBAR_MENU_ROW_Y: f32 = 360.0;
pub(crate) const SLASH_MENU_MAX_HEIGHT: f32 = 330.0;
pub(crate) const SWITCHER_WIDTH_WIDE: f32 = 1000.0;
pub(crate) const SWITCHER_WIDTH: f32 = 600.0;
pub(crate) const SWITCHER_MAX_HEIGHT: f32 = 690.0;
pub(crate) const SWITCHER_MIN_HEIGHT: f32 = 360.0;
pub(crate) const SWITCHER_TOP: f32 = 110.0;
pub(crate) const SWITCHER_MARGIN: f32 = 40.0;
pub(crate) const SWITCHER_BODY_OFFSET: f32 = 92.0;
pub(crate) const SWITCHER_BODY_MIN: f32 = 200.0;
pub(crate) const SWITCHER_LIST_PERCENT: f32 = 56.0;
pub(crate) const SWITCHER_HINT_WIDTH: f32 = 150.0;
pub(crate) const SWITCHER_ROW_HEIGHT: f32 = 34.0;
pub(crate) const MENU_ROW_HEIGHT: f32 = ROW_HEIGHT;
pub(crate) const MENU_ROW_RADIUS: u8 = 6;
pub(crate) const MENU_TEXT_SIZE: f32 = SPACE_14;
pub(crate) const MENU_HINT_SIZE: f32 = SPACE_12;
pub(crate) const ICON_RADIUS: u8 = 4;
pub(crate) const RADIUS_PILL: u8 = 14;

// ---- Comments and discussions --------------------------------------------

/// Width of the anchored block-comment popup.
pub(crate) const COMMENT_POPOVER_WIDTH: f32 = 360.0;
/// Height of the scrolling thread list inside the block popup.
pub(crate) const COMMENT_POPOVER_MAX_HEIGHT: f32 = 220.0;
/// Viewport space kept free on the right of the block popup.
pub(crate) const COMMENT_POPOVER_SCREEN_RESERVE_X: f32 = 400.0;
/// Viewport space kept free below the block popup.
pub(crate) const COMMENT_POPOVER_SCREEN_RESERVE_Y: f32 = 240.0;
/// Width of the mention picker opened from a comment composer.
pub(crate) const COMMENT_MENTION_MENU_WIDTH: f32 = 300.0;
/// Width of the emoji reaction menu.
pub(crate) const COMMENT_REACTION_MENU_WIDTH: f32 = 320.0;
/// Height of the emoji grid inside the reaction menu.
pub(crate) const COMMENT_REACTION_GRID_HEIGHT: f32 = 220.0;
/// Width of the right-side discussion panel.
pub(crate) const DISCUSSION_PANEL_WIDTH: f32 = 420.0;
/// Space reserved below the discussion list for the pinned composer.
pub(crate) const DISCUSSION_LIST_RESERVE: f32 = 220.0;
pub(crate) const DISCUSSION_LIST_MIN_HEIGHT: f32 = 120.0;
/// Minimum width left for the composer text field beside its icon row.
pub(crate) const COMMENT_COMPOSER_MIN_WIDTH: f32 = 120.0;

// ---- Pickers, templates and avatars ---------------------------------------

/// Floating page-icon picker dialog size and position (spec-160).
pub(crate) const PICKER_DIALOG_WIDTH: f32 = 404.0;
pub(crate) const PICKER_DIALOG_HEIGHT: f32 = 344.0;
pub(crate) const PICKER_DIALOG_PADDING: f32 = SPACE_12;
pub(crate) const PICKER_DIALOG_LEFT: f32 = 304.0;
pub(crate) const PICKER_DIALOG_TOP: f32 = 236.0;
/// Picker tab hit target and the filter/shuffle row.
pub(crate) const PICKER_FILTER_HEIGHT: f32 = SPACE_30;
/// Fixed grid area shared by the Emoji and Icons tabs so the dialog does not
/// jump between tabs.
pub(crate) const PICKER_GRID_HEIGHT: f32 = 202.0;
pub(crate) const PICKER_FILTER_WIDTH_RESERVE: f32 = SPACE_34;
pub(crate) const PICKER_SHUFFLE_SIZE: f32 = SPACE_30;
pub(crate) const PICKER_SHUFFLE_GLYPH: f32 = SPACE_16;
/// One emoji/icon grid cell.
pub(crate) const PICKER_CELL_WIDTH: f32 = 34.0;
pub(crate) const PICKER_CELL_HEIGHT: f32 = SPACE_30;
pub(crate) const PICKER_CELL_GAP: f32 = SPACE_2;
pub(crate) const PICKER_EMOJI_SIZE: f32 = SPACE_20;
pub(crate) const PICKER_ICON_INSET: f32 = SPACE_6;
/// Template-card icon well and its glyph.
pub(crate) const TEMPLATE_ICON_WELL: f32 = SPACE_28;
pub(crate) const TEMPLATE_ICON_SIZE: f32 = SPACE_20;
/// Member/account avatar.
pub(crate) const AVATAR_SIZE: f32 = SPACE_28;
pub(crate) const AVATAR_RADIUS: f32 = SPACE_14;

// ---- Library and inline database ------------------------------------------

pub(crate) const LIBRARY_ROW_HEIGHT: f32 = SPACE_34;
pub(crate) const LIBRARY_COLUMN_GAP: f32 = SPACE_12;
#[allow(dead_code)]
pub(crate) const DATABASE_ROW_HEIGHT: f32 = SPACE_28;
#[allow(dead_code)]
pub(crate) const DATABASE_CELL_WIDTH_PAD: f32 = SPACE_6;
#[allow(dead_code)]
pub(crate) const DATABASE_CELL_MIN_WIDTH: f32 = SPACE_40;
#[allow(dead_code)]
pub(crate) const DATABASE_CELL_HEIGHT: f32 = SPACE_20;
#[allow(dead_code)]
pub(crate) const DATABASE_CHIP_INSET_X: f32 = SPACE_8;
#[allow(dead_code)]
pub(crate) const DATABASE_CHIP_INSET_Y: f32 = SPACE_10;
pub(crate) const DATABASE_COLUMN_GAP: f32 = SPACE_30;

/// Width of the classification dropdown beside a preset name.
pub(crate) const PRESET_CLASSIFICATION_WIDTH: f32 = 112.0;

// ---- Dialogs outside the settings window ----------------------------------

/// Shared dialog padding and the wider variant.
pub(crate) const DIALOG_PADDING: f32 = SPACE_12;
pub(crate) const DIALOG_WIDE_PADDING: f32 = SPACE_16;
pub(crate) const WORKSPACE_DIALOG_WIDTH: f32 = 420.0;
pub(crate) const WORKSPACE_DIALOG_HEIGHT: f32 = 224.0;
pub(crate) const TEMPLATE_DIALOG_WIDTH: f32 = 720.0;
pub(crate) const TEMPLATE_DIALOG_HEIGHT: f32 = 600.0;
pub(crate) const HELP_DIALOG_WIDTH: f32 = 560.0;
pub(crate) const HELP_DIALOG_HEIGHT: f32 = 620.0;
pub(crate) const VIDEO_DIALOG_WIDTH: f32 = 520.0;
pub(crate) const VIDEO_DIALOG_HEIGHT: f32 = 360.0;
pub(crate) const VIDEO_LIST_HEIGHT: f32 = 240.0;
/// One row in the shortcut sheet.
pub(crate) const HELP_ROW_HEIGHT: f32 = 38.0;
pub(crate) const HELP_ROW_INSET: f32 = SPACE_4;
pub(crate) const HELP_ROW_LABEL_Y: f32 = SPACE_12;
pub(crate) const HELP_ROW_SOURCE_Y: f32 = SPACE_28;
pub(crate) const ONBOARDING_DIALOG_WIDTH: f32 = 520.0;
pub(crate) const ONBOARDING_DIALOG_HEIGHT: f32 = 540.0;
/// Onboarding choice row: icon well and two text lines.
pub(crate) const ONBOARDING_CHOICE_HEIGHT: f32 = 96.0;
pub(crate) const ONBOARDING_ICON_X: f32 = SPACE_18;
pub(crate) const ONBOARDING_ICON_Y: f32 = SPACE_34;
pub(crate) const ONBOARDING_TEXT_X: f32 = SPACE_60;
pub(crate) const ONBOARDING_TITLE_Y: f32 = SPACE_30;
pub(crate) const ONBOARDING_DESC_Y: f32 = SPACE_52;
pub(crate) const FONT_ONBOARDING_ICON: f32 = SPACE_24;
pub(crate) const PAGE_ACTIONS_WIDTH: f32 = 300.0;
pub(crate) const PAGE_ACTIONS_HEIGHT: f32 = 620.0;
pub(crate) const PAGE_ACTIONS_TOP: f32 = 76.0;
pub(crate) const FONT_VERSION_TITLE: f32 = SPACE_20;
pub(crate) const VERSION_DIALOG_WIDTH: f32 = 560.0;
pub(crate) const VERSION_DIALOG_HEIGHT: f32 = 560.0;
pub(crate) const SHARE_DIALOG_WIDTH: f32 = 460.0;
pub(crate) const SHARE_DIALOG_HEIGHT: f32 = 372.0;
/// Extra share-popover height for the E2EE status, device count and actions.
pub(crate) const SHARE_E2EE_EXTRA_HEIGHT: f32 = 84.0;
pub(crate) const SHARE_RIGHT_INSET: f32 = 480.0;
pub(crate) const SHARE_TOP: f32 = 82.0;
pub(crate) const SHARE_INVITE_RESERVE: f32 = SPACE_80;
pub(crate) const SHARE_INVITE_MIN_WIDTH: f32 = 220.0;
pub(crate) const SHARE_MEMBER_ROW_HEIGHT: f32 = 46.0;
pub(crate) const SHARE_MEMBER_AVATAR_INSET: f32 = SPACE_18;
pub(crate) const SHARE_TEXT_INSET: f32 = 44.0;
pub(crate) const SHARE_SECTION_INSET: f32 = SPACE_20;
pub(crate) const SHARE_SECTION_LABEL_Y: f32 = SPACE_14;
pub(crate) const SHARE_SECTION_VALUE_Y: f32 = SPACE_34;
pub(crate) const SHARE_DOWNLOAD_INSET_X: f32 = SPACE_30;
pub(crate) const SHARE_DOWNLOAD_INSET_Y: f32 = SPACE_52;
pub(crate) const SHARE_DOWNLOAD_WIDTH: f32 = 84.0;
pub(crate) const SHARE_DOWNLOAD_HEIGHT: f32 = 26.0;
pub(crate) const INBOX_WIDTH: f32 = 420.0;
pub(crate) const SETTINGS_FIELD_WIDTH: f32 = 320.0;

/// Dialog title and template-card name sizes.
pub(crate) const FONT_DIALOG_TITLE: f32 = SPACE_22;
pub(crate) const FONT_TEMPLATE_NAME: f32 = SPACE_16;

// ---- Selection-toolbar panels ---------------------------------------------

pub(crate) const TOOLBAR_COLOR_PANEL_WIDTH: f32 = 220.0;
pub(crate) const TOOLBAR_COLOR_PANEL_HEIGHT: f32 = 220.0;
pub(crate) const TOOLBAR_LINK_PANEL_WIDTH: f32 = 320.0;
pub(crate) const TOOLBAR_LINK_PANEL_HEIGHT: f32 = 320.0;
pub(crate) const TOOLBAR_COMMENT_PANEL_WIDTH: f32 = 340.0;
pub(crate) const TOOLBAR_COMMENT_PANEL_HEIGHT: f32 = 300.0;
pub(crate) const TOOLBAR_MORE_PANEL_WIDTH: f32 = 220.0;
pub(crate) const TOOLBAR_MORE_PANEL_HEIGHT: f32 = 300.0;
pub(crate) const TOOLBAR_REACT_PANEL_WIDTH: f32 = 340.0;
pub(crate) const TOOLBAR_REACT_PANEL_HEIGHT: f32 = 300.0;
pub(crate) const TOOLBAR_REACT_GRID_HEIGHT: f32 = 230.0;

// ---- Font sizes -----------------------------------------------------------

pub(crate) const ICON_PICKER_COLUMNS: usize = 9;
pub(crate) const ICON_PICKER_ROW_HEIGHT: f32 = SPACE_32;

pub(crate) const FONT_MICRO: f32 = SPACE_10;
pub(crate) const FONT_CAPTION: f32 = SPACE_12;
/// 13 px is a common compact label size. Font sizes are not layout
/// arithmetic, so this is the documented odd font token alongside the
/// hairline stroke.
pub(crate) const FONT_SMALL: f32 = 13.0;
pub(crate) const FONT_BODY: f32 = SPACE_14;
pub(crate) const FONT_ROW: f32 = FONT_SMALL;
pub(crate) const FONT_SUBTITLE: f32 = SPACE_18;
pub(crate) const FONT_TITLE: f32 = SPACE_28;
pub(crate) const FONT_PAGE_TITLE: f32 = SPACE_44;
pub(crate) const FONT_CLOSE: f32 = SPACE_18;

// ---- Strokes --------------------------------------------------------------

/// Hairline strokes stay 1 px so borders remain crisp at 1x. This and
/// `FONT_SMALL` are the documented non-even tokens.
pub(crate) const STROKE_HAIRLINE: f32 = 1.0;
pub(crate) const STROKE_EMPHASIS: f32 = SPACE_2;
