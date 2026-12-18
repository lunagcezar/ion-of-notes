#![cfg(feature = "spelling")]

mod common;

use ion_of_notes::spelling::{
    DictionaryPreferences, DictionarySource, SpellChecker, bundled_dictionaries,
};

#[test]
fn bundled_dictionaries_are_usable_and_separate_from_custom_sources() {
    let all = ion_of_notes::spelling::bundled_dictionaries();
    assert_eq!(all.len(), 54);
    let mut preferences = DictionaryPreferences::default();
    let mut failures = Vec::new();
    for dictionary in all {
        assert!(preferences.set_bundled_enabled(&dictionary.locale, true));
        let (checker, error) = preferences.load();
        if let Some(error) = error {
            failures.push(error);
        } else {
            assert!(!checker.is_empty(), "{}", dictionary.locale);
        }
        preferences.set_bundled_enabled(&dictionary.locale, false);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(preferences.set_bundled_enabled("en-US", true));
    assert!(!preferences.remove(0));
    assert!(!preferences.set_bundled_enabled("unknown-fixture", true));
    let restored: DictionaryPreferences =
        serde_json::from_str(&serde_json::to_string(&preferences).unwrap()).unwrap();
    assert!(restored.bundled_enabled("en-US"));
    assert!(restored.load().0.errors("notebooks").is_empty());
}

#[test]
fn default_dictionaries_follow_the_interface_language_and_migrate_once() {
    for (language, locale) in [("en", "en-US"), ("pt-BR", "pt-BR"), ("eo", "eo")] {
        let preferences = DictionaryPreferences::default_for_language(language);
        assert!(preferences.bundled_enabled(locale), "{language}");
        assert!(!preferences.load().0.is_empty(), "{language}");
    }

    let mut legacy: DictionaryPreferences = serde_json::from_str("[]").unwrap();
    assert!(legacy.migrate_default_for_language("pt-BR"));
    assert!(legacy.bundled_enabled("pt-BR"));
    assert!(!legacy.migrate_default_for_language("en"));
    assert!(legacy.bundled_enabled("pt-BR"));
    assert!(!legacy.bundled_enabled("en-US"));
    legacy.set_bundled_enabled("pt-BR", false);
    assert!(!legacy.migrate_default_for_language("pt-BR"));
    assert!(!legacy.bundled_enabled("pt-BR"));
}

#[test]
fn bundled_dictionary_catalog_is_sorted_by_display_name() {
    let names: Vec<String> = bundled_dictionaries()
        .iter()
        .map(|item| item.name.to_lowercase())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn bundled_dictionary_data_matches_its_provenance_manifest() {
    use sha2::{Digest, Sha256};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/dictionaries");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["upstream"]["revision"].as_str().unwrap().len(), 40);
    for item in manifest["dictionaries"].as_array().unwrap() {
        let path = root.join(item["path"].as_str().unwrap());
        for file in ["index.aff", "index.dic", "license"] {
            let actual = Sha256::digest(std::fs::read(path.join(file)).unwrap());
            assert_eq!(
                format!("{actual:x}"),
                item["sha256"][file].as_str().unwrap(),
                "{path:?}/{file}"
            );
        }
    }
}
#[test]
fn editing_preserves_selection_and_removing_keeps_the_hunspell_files() {
    let aff = common::temp_path("managed", "aff");
    let dic = aff.with_extension("dic");
    std::fs::write(&aff, "SET UTF-8\n").unwrap();
    std::fs::write(&dic, "1\nhello\n").unwrap();
    let mut preferences = DictionaryPreferences::default();
    let source = |name| DictionarySource::new(name, "en-us", aff.clone(), dic.clone()).unwrap();
    preferences.import(source("English")).unwrap();
    preferences.entries[0].enabled = false;
    let (checker, _) = preferences.replace(0, source("American English")).unwrap();
    assert!(checker.is_empty());
    assert_eq!(preferences.entries[0].source.name, "American English");
    preferences.entries[0].enabled = true;
    assert!(preferences.load().0.errors("hello").is_empty());
    assert!(preferences.remove(0));
    assert!(preferences.load().0.is_empty());
    assert!(aff.exists() && dic.exists());
    std::fs::remove_file(aff).unwrap();
    std::fs::remove_file(dic).unwrap();
}

#[test]
fn multilingual_check_accepts_words_from_either_dictionary_and_reports_byte_ranges() {
    let mut checker = SpellChecker::default();
    checker.add("SET UTF-8\n", "2\nhello\nworld\n").unwrap();
    checker.add("SET UTF-8\n", "2\ncoração\nsaudade\n").unwrap();

    let text = "👋 hello, coração, saudade ande https://example.com/foo";
    let errors = checker.errors(text);
    let words: Vec<_> = errors.iter().map(|range| &text[range.clone()]).collect();
    assert_eq!(words, ["ande"]);
    assert!(
        checker
            .suggestions("helllo")
            .iter()
            .any(|word| word == "hello")
    );
}

#[test]
fn independently_chosen_files_use_affix_rules_in_each_selected_language() {
    let paths = [
        common::temp_path("english-rules", "aff"),
        common::temp_path("english-words", "dic"),
        common::temp_path("portuguese-rules", "aff"),
        common::temp_path("portuguese-words", "dic"),
    ];
    let aff = "SET UTF-8\nSFX S Y 1\nSFX S 0 s .\n";
    for (path, contents) in paths
        .iter()
        .zip([aff, "1\nnotebook/S\n", aff, "1\namigo/S\n"])
    {
        std::fs::write(path, contents).unwrap();
    }
    let mut preferences = DictionaryPreferences::default();
    let english =
        DictionarySource::new(" English ", " EN-US ", paths[0].clone(), paths[1].clone()).unwrap();
    let portuguese =
        DictionarySource::new("Português", "pt-BR", paths[2].clone(), paths[3].clone()).unwrap();
    assert_eq!(english.name, "English");
    assert_eq!(english.code, "en-us");
    preferences.import(english.clone()).unwrap();
    preferences.import(portuguese).unwrap();
    assert!(preferences.import(english).is_err());
    let saved = serde_json::to_string(&preferences).unwrap();
    let mut preferences: DictionaryPreferences = serde_json::from_str(&saved).unwrap();
    let (checker, error) = preferences.load();
    assert!(error.is_none());
    let text = "notebooks amigos amigoss";
    let errors: Vec<_> = checker
        .errors(text)
        .into_iter()
        .map(|range| &text[range])
        .collect();
    assert_eq!(errors, ["amigoss"]);
    preferences
        .entries
        .iter_mut()
        .find(|entry| entry.source.code == "en-us")
        .unwrap()
        .enabled = false;
    let (checker, _) = preferences.load();
    assert_eq!(checker.errors(text), [0..9, 17..24]);

    for path in paths {
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn import_rejects_invalid_pairs_and_preserves_legacy_preferences() {
    let aff = common::temp_path("legacy", "aff");
    let dic = aff.with_extension("dic");
    std::fs::write(&aff, "SET UTF-8\n").unwrap();
    std::fs::write(&dic, "1\nhello\n").unwrap();
    let mut preferences: DictionaryPreferences =
        serde_json::from_value(serde_json::json!({ aff.to_string_lossy(): true })).unwrap();
    assert!(preferences.load().0.errors("hello").is_empty());
    assert!(DictionarySource::new("English", "en--US", aff.clone(), dic.clone()).is_err());
    let separate_dic = common::temp_path("broken-words", "dic");
    let separate_aff = common::temp_path("broken-rules", "aff");
    std::fs::write(&separate_dic, "invalid header\nhello\n").unwrap();
    std::fs::write(&separate_aff, "FLAG invalid\n").unwrap();
    let broken =
        DictionarySource::new("English", "en-us", aff.clone(), separate_dic.clone()).unwrap();
    assert!(preferences.import(broken).is_err());
    let broken =
        DictionarySource::new("English", "en-us", separate_aff.clone(), dic.clone()).unwrap();
    assert!(preferences.import(broken).is_err());
    assert_eq!(preferences.entries.len(), 1);
    let saved = serde_json::to_string(&preferences).unwrap();
    let restored: DictionaryPreferences = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored, preferences);
    for path in [aff, dic, separate_dic, separate_aff] {
        std::fs::remove_file(path).unwrap();
    }
}
