//! Pure settings search matching and the settings row table (no egui, no
//! state).
//!
//! The settings window keeps its navigation and rows in one place; this helper
//! decides whether a section or row matches the query and owns the row catalog
//! used by both filtering and rendering. Keeping it pure makes the behavior
//! testable without opening a window (spec-015, spec-016 A9).

/// One searchable row inside a settings page.
///
/// `title` and `description` are the canonical English search text; the render
/// functions may display a translated label instead, but the catalog stays the
/// single source of truth for matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsRow {
    pub id: &'static str,
    pub section: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

/// Return true when the query is empty or appears in the title/description.
///
/// Matching is case-insensitive and trims the query, so typing spaces does not
/// hide every section.
pub fn settings_matches(query: &str, title: &str, description: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let query = query.to_lowercase();
    [title, description].into_iter().any(|text| {
        text.to_lowercase().contains(&query)
            || crate::i18n::ui_text(text).to_lowercase().contains(&query)
    })
}

const ACCOUNT_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "profile",
        section: "Profile",
        title: "Preferred name",
        description: "Choose your preferred name and profile photo.",
    },
    SettingsRow {
        id: "email",
        section: "Profile",
        title: "Email",
        description: "Email address used to sign in.",
    },
    SettingsRow {
        id: "delete_account",
        section: "Support",
        title: "Delete my account",
        description: "Permanently remove your account and revoke its sessions.",
    },
    SettingsRow {
        id: "devices",
        section: "Devices",
        title: "Active sessions",
        description: "Review your sessions and sign out other devices.",
    },
    SettingsRow {
        id: "user_id",
        section: "User ID",
        title: "User ID",
        description: "Copy your workspace identity.",
    },
];

const PREFERENCES_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "theme",
        section: "Appearance",
        title: "Theme",
        description: "Choose a theme for this device.",
    },
    SettingsRow {
        id: "high_contrast",
        section: "Appearance",
        title: "High contrast",
        description: "Increase the contrast of secondary text and borders.",
    },
    SettingsRow {
        id: "enter_new_line",
        section: "Input options",
        title: "Use Enter to add a new line",
        description: "Applies to messages and comments. Press Ctrl+Enter to submit or Shift+Enter for a new line.",
    },
    SettingsRow {
        id: "language",
        section: "Language and time",
        title: "Language",
        description: "Choose the language used by the interface.",
    },
    SettingsRow {
        id: "number_format",
        section: "Language and time",
        title: "Number format",
        description: "Choose how numbers and currencies are displayed.",
    },
    SettingsRow {
        id: "time_format",
        section: "Language and time",
        title: "Time format",
        description: "Choose a 12-hour or 24-hour clock.",
    },
    SettingsRow {
        id: "text_direction",
        section: "Language and time",
        title: "Text direction",
        description: "The browser editor supports right-to-left writing. The native editor currently uses left-to-right text layout.",
    },
    SettingsRow {
        id: "spellchecker",
        section: "Language and time",
        title: "Spellchecker languages",
        description: "Choose one or more local dictionaries for multilingual editing.",
    },
    SettingsRow {
        id: "week_start",
        section: "Language and time",
        title: "Start week on Monday",
        description: "Show Monday first in the database calendar.",
    },
    SettingsRow {
        id: "date_style",
        section: "Language and time",
        title: "Date format",
        description: "Choose how dates appear throughout the desktop app.",
    },
    SettingsRow {
        id: "automatic_time_zone",
        section: "Language and time",
        title: "Set time zone automatically",
        description: "Follow your device time zone for dates and times shown in the editor.",
    },
    SettingsRow {
        id: "time_zone",
        section: "Language and time",
        title: "Time zone",
        description: "Choose the time zone used when automatic detection is off.",
    },
    SettingsRow {
        id: "new_tab_search",
        section: "Desktop app",
        title: "Search in new tabs",
        description: "Open the page picker when you add a tab.",
    },
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    SettingsRow {
        id: "quick_search",
        section: "Desktop app",
        title: "Quick search",
        description: "Open workspace search and the assistant with global shortcuts.",
    },
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    SettingsRow {
        id: "command_shortcut",
        section: "Desktop app",
        title: "Command search shortcut",
        description: "Set the key combination for the floating search window.",
    },
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    SettingsRow {
        id: "assistant_shortcut",
        section: "Desktop app",
        title: "Assistant shortcut",
        description: "Set the key combination for the floating assistant window.",
    },
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    SettingsRow {
        id: "open_at_login",
        section: "Desktop app",
        title: "Open at login",
        description: "Start ion-of-notes when you sign in to this device.",
    },
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    SettingsRow {
        id: "background_at_login",
        section: "Desktop app",
        title: "Start in the background",
        description: "Keep the workspace window hidden when opening at login.",
    },
    SettingsRow {
        id: "auto_hide_tabs",
        section: "Desktop app",
        title: "Auto-hide tabs",
        description: "Hide the tabs while typing and reveal them when you point at the title bar.",
    },
    SettingsRow {
        id: "default_page",
        section: "Desktop app",
        title: "Default page",
        description: "Choose what opens in a new tab, when switching workspaces, or when starting without restored tabs.",
    },
    SettingsRow {
        id: "on_startup",
        section: "Desktop app",
        title: "On startup",
        description: "Restore your tabs or open your default page when the desktop app starts.",
    },
    SettingsRow {
        id: "mobile",
        section: "Mobile app",
        title: "Mobile preferences",
        description: "Choose navigation, spacing and writing direction in the mobile browser client.",
    },
    SettingsRow {
        id: "remember_last_page",
        section: "Privacy",
        title: "Remember the last page",
        description: "Keep the last visited page on this device for the next launch.",
    },
    SettingsRow {
        id: "privacy",
        section: "Privacy",
        title: "View history and profile discovery",
        description: "Page views and public profiles are not published by the desktop app.",
    },
];

const NOTIFICATION_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "push_comments",
        section: "Desktop alerts",
        title: "Desktop attention for comments",
        description: "Ask your operating system to get your attention when a new comment arrives while the window is in the background.",
    },
    SettingsRow {
        id: "in_app",
        section: "In-app notifications",
        title: "New comments",
        description: "Show an in-app banner for new comments and mentions you can access.",
    },
    SettingsRow {
        id: "test_notification",
        section: "In-app notifications",
        title: "Send test notification",
        description: "Preview the banner in this window.",
    },
    SettingsRow {
        id: "email_delivery",
        section: "Email notifications",
        title: "Delivery status",
        description: "This workspace sends notification email through Resend.",
    },
    SettingsRow {
        id: "email_activity",
        section: "Email notifications",
        title: "Replies and mentions",
        description: "Receive email when someone mentions you or replies to a discussion you participate in.",
    },
    SettingsRow {
        id: "email_page_updates",
        section: "Email notifications",
        title: "Page updates",
        description: "Get a weekly summary for pages you create or follow.",
    },
    SettingsRow {
        id: "email_digest",
        section: "Email notifications",
        title: "Workspace digest",
        description: "Get a summary of updated pages on Mondays at 08:00 UTC.",
    },
    SettingsRow {
        id: "email_test",
        section: "Email notifications",
        title: "Test email delivery",
        description: "Send a test email to the address on your account.",
    },
];

const ENCRYPTION_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "e2ee_status",
        section: "End-to-end encryption",
        title: "Encryption mode",
        description: "Show whether this workspace is conventional or end-to-end encrypted.",
    },
    SettingsRow {
        id: "e2ee_lock",
        section: "End-to-end encryption",
        title: "Workspace lock",
        description: "Lock or unlock the workspace encryption key on this device.",
    },
    SettingsRow {
        id: "e2ee_recovery",
        section: "Recovery",
        title: "Recovery key",
        description: "Save or use the recovery key to unlock this workspace on a new device.",
    },
    SettingsRow {
        id: "e2ee_devices",
        section: "Devices",
        title: "Trusted devices",
        description: "Review devices registered for encrypted workspace access.",
    },
];

const GENERAL_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "workspace_name",
        section: "Workspace identity",
        title: "Workspace name",
        description: "Shown in the workspace menu and sidebar.",
    },
    SettingsRow {
        id: "icon",
        section: "Workspace identity",
        title: "Workspace icon",
        description: "Choose an emoji or upload an image for this workspace.",
    },
    SettingsRow {
        id: "landing_page",
        section: "Workspace identity",
        title: "Custom landing page",
        description: "Choose the first page to open when no last-visited page is available.",
    },
    SettingsRow {
        id: "workspace_digest",
        section: "Email policy",
        title: "Allow workspace digest emails",
        description: "Members can opt in from their own Notifications settings.",
    },
    SettingsRow {
        id: "allow_page_update_digest",
        section: "Email policy",
        title: "Allow page update digest emails",
        description: "Let members receive weekly updates about pages they create or follow.",
    },
    SettingsRow {
        id: "sidebar_options",
        section: "Navigation",
        title: "Sidebar shortcuts",
        description: "Choose which workspace tools appear in the sidebar.",
    },
    SettingsRow {
        id: "allowed_domains",
        section: "Access",
        title: "Allowed email domains",
        description: "Restrict registration to invitations for these email domains.",
    },
    SettingsRow {
        id: "data_export",
        section: "Export",
        title: "Workspace content",
        description: "Save pages and their folder structure as Markdown.",
    },
    SettingsRow {
        id: "people_directory",
        section: "People",
        title: "People directory",
        description: "Show the workspace directory.",
    },
    SettingsRow {
        id: "recent_activity",
        section: "People",
        title: "Show recent activity",
        description: "Allow recent activity on workspace profiles.",
    },
    SettingsRow {
        id: "hover_cards",
        section: "People",
        title: "Hover cards",
        description: "Allow profile cards on hover.",
    },
    SettingsRow {
        id: "danger_zone",
        section: "Danger zone",
        title: "Delete workspace",
        description: "Permanently remove a local workspace from this device.",
    },
    SettingsRow {
        id: "workspace_id",
        section: "Workspace ID",
        title: "Workspace ID",
        description: "Copy the identifier for this workspace.",
    },
];

const SIDEBAR_ROWS: &[SettingsRow] = &[SettingsRow {
    id: "sidebar_presets",
    section: "Tab presets",
    title: "Tab presets",
    description: "Manage sidebar tabs, shortcuts, and sections.",
}];

const OFFLINE_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "auto_download",
        section: "Offline",
        title: "Automatic downloads",
        description: "Download pages for offline use",
    },
    SettingsRow {
        id: "offline_pages",
        section: "Offline",
        title: "Offline pages",
        description: "Search pages available offline",
    },
];

const PEOPLE_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "guests",
        section: "Access",
        title: "Guests",
        description: "People invited as guests.",
    },
    SettingsRow {
        id: "members",
        section: "Access",
        title: "Members",
        description: "Workspace members and owners.",
    },
    SettingsRow {
        id: "groups",
        section: "Access",
        title: "Groups",
        description: "Organize workspace members and guests into groups.",
    },
];

const AI_ROWS: &[SettingsRow] = &[
    SettingsRow {
        id: "provider",
        section: "Connection",
        title: "Provider",
        description: "Choose Ollama, LM Studio, or llama.cpp",
    },
    SettingsRow {
        id: "connection",
        section: "Connection",
        title: "Connection status",
        description: "Check whether the model provider is reachable",
    },
    SettingsRow {
        id: "endpoint",
        section: "Connection",
        title: "Service endpoint",
        description: "host:port on your network",
    },
    SettingsRow {
        id: "model",
        section: "Connection",
        title: "Model",
        description: "Choose a model reported by the provider",
    },
    SettingsRow {
        id: "prefer_cli",
        section: "Connection",
        title: "Prefer the ollama CLI",
        description: "Use the CLI when it is in PATH",
    },
    SettingsRow {
        id: "try_it",
        section: "Try it",
        title: "Ask a test question",
        description: "Send a short prompt to the configured model",
    },
    SettingsRow {
        id: "shortcut",
        section: "Try it",
        title: "Shortcut",
        description: "Shift+Ctrl+J opens the assistant",
    },
];

/// The row catalog for one settings page. Pages without rows use the generic
/// section description.
pub fn rows_for(page: &str) -> &'static [SettingsRow] {
    match page {
        "Account" => ACCOUNT_ROWS,
        "Preferences" => PREFERENCES_ROWS,
        "Notifications" => NOTIFICATION_ROWS,
        "General" => GENERAL_ROWS,
        "Encryption" => ENCRYPTION_ROWS,
        "Sidebar" => SIDEBAR_ROWS,
        "Offline" => OFFLINE_ROWS,
        "People" => PEOPLE_ROWS,
        "AI assistant" => AI_ROWS,
        _ => &[],
    }
}

/// Rows inside one page that match the query, in display order.
pub fn visible_rows(page: &str, query: &str) -> Vec<&'static SettingsRow> {
    let query = query.trim();
    let entire_page = page.eq_ignore_ascii_case(query);
    rows_for(page)
        .iter()
        .filter(|row| {
            entire_page
                || row.section.eq_ignore_ascii_case(query)
                || settings_matches(query, row.title, row.description)
        })
        .collect()
}

/// Whether a settings section should stay in the rail: either the section
/// itself matches, or at least one row inside it matches.
pub fn section_matches(query: &str, page: &str, description: &str) -> bool {
    settings_matches(query, page, description) || !visible_rows(page, query).is_empty()
}
