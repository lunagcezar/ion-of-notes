//! Locale completeness and translation lookup tests (spec-028).

use ion_of_notes::i18n;
use std::collections::HashSet;
use std::path::Path;

fn keys(path: &str) -> HashSet<String> {
    let text = std::fs::read_to_string(Path::new(path)).unwrap();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || !line.contains(':') {
                return None;
            }
            Some(line.split_once(':').unwrap().0.trim().to_string())
        })
        .filter(|key| !matches!(key.as_str(), "en" | "pt-BR" | "eo"))
        .collect()
}

#[test]
fn every_english_key_exists_in_all_locales() {
    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");

    let missing_pt: Vec<_> = en.difference(&pt).cloned().collect();
    let missing_eo: Vec<_> = en.difference(&eo).cloned().collect();
    assert!(missing_pt.is_empty(), "missing pt-BR keys: {missing_pt:?}");
    assert!(missing_eo.is_empty(), "missing eo keys: {missing_eo:?}");
}

#[test]
fn translations_switch_with_the_locale() {
    i18n::set_locale("en");
    assert_eq!(i18n::t("library"), "Library");
    assert_eq!(i18n::current_locale(), "en");

    #[cfg(feature = "desktop")]
    let english_emoji = {
        let emoji = ion_of_notes::ui::EMOJI
            .iter()
            .find(|entry| entry.glyph == "😍")
            .unwrap();
        (emoji, ion_of_notes::ui::localized_name(emoji))
    };
    i18n::set_locale("pt-BR");
    #[cfg(feature = "desktop")]
    assert_ne!(
        ion_of_notes::ui::localized_name(english_emoji.0),
        english_emoji.1
    );
    assert_eq!(i18n::t("library"), "Biblioteca");
    assert_eq!(
        i18n::t_arg(
            "server_status_connected_to",
            "endpoint",
            "http://localhost:8787"
        ),
        "Conectado a http://localhost:8787"
    );
    assert_eq!(i18n::label_for("pt-BR"), "Português (Brasil)");
    assert_eq!(
        i18n::ui_text("Choose a theme for this device."),
        "Escolha um tema para este dispositivo."
    );
    assert_eq!(i18n::ui_text("Server URL"), "URL do servidor");
    assert_eq!(
        i18n::ui_text("Unknown application copy"),
        "Unknown application copy"
    );

    i18n::set_locale("eo");
    assert_eq!(i18n::t("library"), "Biblioteko");
    assert_eq!(
        i18n::t_arg("server_status_connected_to", "endpoint", "%{endpoint}"),
        "Konektita al %{endpoint}"
    );
    assert_eq!(i18n::t("server_status_connecting"), "Konektante…");
    assert_eq!(
        i18n::ui_text("Spellchecker languages"),
        "Lingvoj de la literumilo"
    );

    i18n::set_locale("unknown");
    assert_eq!(i18n::current_locale(), "en");
    assert_eq!(i18n::t("library"), "Library");
}

#[test]
fn connection_statuses_have_explicit_keys_in_the_locale_catalog() {
    let en = keys("locales/en.yml");
    let source = include_str!("../src/ui/server_status.rs");
    for key in source
        .split('"')
        .filter(|word| word.starts_with("server_status_"))
    {
        assert!(en.contains(key), "missing source locale key {key}");
    }
}
