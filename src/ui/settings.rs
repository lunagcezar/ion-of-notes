//! Settings navigation, editing and device preferences.

/// Settings dialog and preference state.
pub(super) struct SettingsState {
    pub import_job: Option<super::imports::ImportJob>,
    pub imported_batches: std::collections::HashMap<String, Vec<usize>>,

    pub spelling: std::sync::Arc<crate::spelling::SpellChecker>,
    pub spelling_error: Option<String>,
    pub dictionary_draft: Option<super::spellcheck::DictionaryDraft>,
    pub people: super::people::PeopleState,
    pub device: super::device_preferences::DevicePreferences,
    pub open: bool,
    pub page: String,
    pub query: String,
    pub status: Option<String>,
    pub dark: bool,
    pub theme_dirty: bool,
    pub database_display: super::commands::DatabaseDisplay,
    pub zoom: f32,
    pub zoom_dirty: bool,
}
