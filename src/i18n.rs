//! Internationalization helpers (English, Portuguese (Brazil), Esperanto).
//!
//! Uses `rust-i18n` locale files under `app/locales/`. The active locale is
//! set globally for the UI; persistence of the preference is handled by the
//! settings layer.

pub const SUPPORTED: &[(&str, &str)] = &[
    ("en", "English (US)"),
    ("pt-BR", "Português (Brasil)"),
    ("eo", "Esperanto"),
];

pub fn set_locale(locale: &str) {
    let locale = if SUPPORTED.iter().any(|(code, _)| *code == locale) {
        locale
    } else {
        "en"
    };
    rust_i18n::set_locale(locale);
}

pub fn label_for(locale: &str) -> &'static str {
    SUPPORTED
        .iter()
        .find(|(code, _)| *code == locale)
        .map(|(_, label)| *label)
        .unwrap_or("English (US)")
}

pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}

/// Translate one key in the current locale.
///
/// Keeping this helper in one place means the UI can pass dynamic label keys
/// (for example a settings tab name) without repeating the macro at every call
/// site (spec-028).
pub fn t(key: &str) -> String {
    let locale = rust_i18n::locale().to_string();
    let key = format!("{locale}.{key}");
    crate::_rust_i18n_translate(&locale, &key).to_string()
}

/// Translate a key that contains a `%{count}` placeholder.
pub fn t_count(key: &str, count: usize) -> String {
    t_arg(key, "count", &count.to_string())
}

/// Translate a counted message with singular and plural keys.
pub fn t_plural(one_key: &str, other_key: &str, count: usize) -> String {
    let key = if count == 1 { one_key } else { other_key };
    t_count(key, count)
}

/// Substitute one named argument in the translated template.
pub fn t_arg(key: &str, name: &str, value: &str) -> String {
    t(key).replace(&format!("%{{{name}}}"), value)
}

/// Translate static desktop UI copy while preserving English fallback.
pub fn ui_text(source: &str) -> String {
    let locale = rust_i18n::locale().to_string();
    if locale == "en" {
        return source.to_owned();
    }
    let key = source
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("_")
        .to_ascii_lowercase();
    let key = format!("{locale}.ui_{key}");
    let translated = crate::_rust_i18n_translate(&locale, &key);
    if translated == key
        || translated
            .strip_prefix(&locale)
            .and_then(|value| value.strip_prefix('.'))
            == Some(key.as_str())
    {
        source.to_owned()
    } else {
        translated.into_owned()
    }
}
