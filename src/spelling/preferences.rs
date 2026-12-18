use super::{SpellChecker, bundled_dictionaries};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

/// A local Hunspell file pair and its language metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionarySource {
    pub name: String,
    pub code: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

impl DictionarySource {
    pub fn new(name: &str, code: &str, aff: PathBuf, dic: PathBuf) -> Result<Self, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return Err("Enter a language name between 1 and 100 characters.".into());
        }
        let code = code.trim().to_ascii_lowercase();
        let mut parts = code.split('-');
        let language = parts.next().unwrap_or_default();
        if !(2..=8).contains(&language.len())
            || !language.bytes().all(|byte| byte.is_ascii_alphabetic())
            || !parts.all(|part| {
                (1..=8).contains(&part.len())
                    && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
        {
            return Err("Enter a language code such as en-us or pt-br.".into());
        }
        for (path, extension) in [(&aff, "aff"), (&dic, "dic")] {
            if !path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(extension))
            {
                return Err(format!("Choose a Hunspell .{extension} file."));
            }
        }
        Ok(Self {
            name: name.into(),
            code,
            aff,
            dic,
        })
    }

    pub(super) fn add_to(&self, checker: &mut SpellChecker) -> Result<(), String> {
        let aff = read_dictionary(&self.aff)?;
        let dic = read_dictionary(&self.dic)?;
        if aff.trim_matches('\u{feff}').trim().is_empty() {
            return Err("The Hunspell .aff file is empty.".into());
        }
        checker.add(&aff, &dic)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryPreference {
    pub source: DictionarySource,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DictionaryPreferences {
    pub entries: Vec<DictionaryPreference>,
    bundled: BTreeSet<String>,
    #[serde(default)]
    defaults_initialized: bool,
}

impl<'de> Deserialize<'de> for DictionaryPreferences {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum SavedDictionaries {
            Current {
                entries: Vec<DictionaryPreference>,
                #[serde(default)]
                bundled: BTreeSet<String>,
                #[serde(default)]
                defaults_initialized: bool,
            },
            Entries(Vec<DictionaryPreference>),
            Legacy(BTreeMap<PathBuf, bool>),
        }
        let (entries, bundled, defaults_initialized) =
            match SavedDictionaries::deserialize(deserializer)? {
                SavedDictionaries::Current {
                    entries,
                    bundled,
                    defaults_initialized,
                } => {
                    return Ok(Self {
                        entries,
                        bundled,
                        defaults_initialized,
                    });
                }
                SavedDictionaries::Entries(entries) => (entries, BTreeSet::new(), false),
                SavedDictionaries::Legacy(paths) => {
                    let explicit = !paths.is_empty();
                    let entries = paths
                        .into_iter()
                        .map(|(aff, enabled)| {
                            let name = aff
                                .file_stem()
                                .unwrap_or(aff.as_os_str())
                                .to_string_lossy()
                                .into_owned();
                            DictionaryPreference {
                                source: DictionarySource {
                                    name,
                                    code: String::new(),
                                    dic: aff.with_extension("dic"),
                                    aff,
                                },
                                enabled,
                            }
                        })
                        .collect();
                    (entries, BTreeSet::new(), explicit)
                }
            };
        Ok(Self {
            entries,
            bundled,
            defaults_initialized,
        })
    }
}

impl DictionaryPreferences {
    /// Preferences with the bundled dictionary for the interface language
    /// enabled on first use.
    pub fn default_for_language(language: &str) -> Self {
        let mut preferences = Self::default();
        preferences.migrate_default_for_language(language);
        preferences
    }

    /// Enable the bundled dictionary matching the interface language once.
    /// Existing preferences, including an explicit empty selection, are kept.
    pub fn migrate_default_for_language(&mut self, language: &str) -> bool {
        if self.defaults_initialized {
            return false;
        }
        self.defaults_initialized = true;
        if !self.entries.is_empty() || !self.bundled.is_empty() {
            return false;
        }
        let Some(locale) = default_bundled_locale(language) else {
            return false;
        };
        self.set_bundled_enabled(locale, true)
    }
    pub fn bundled_enabled(&self, locale: &str) -> bool {
        self.bundled.contains(locale)
    }

    pub fn set_bundled_enabled(&mut self, locale: &str, enabled: bool) -> bool {
        if enabled {
            bundled_dictionaries()
                .iter()
                .any(|item| item.locale == locale)
                && self.bundled.insert(locale.to_owned())
        } else {
            self.bundled.remove(locale)
        }
    }

    /// Update an existing entry while retaining its position and enabled state.
    pub fn replace(
        &mut self,
        index: usize,
        source: DictionarySource,
    ) -> Result<(SpellChecker, Option<String>), String> {
        if index >= self.entries.len() {
            return Err("This dictionary no longer exists.".into());
        }
        let source = self.validate_source(source, Some(index))?;
        source.add_to(&mut SpellChecker::default())?;
        self.entries[index].source = source;
        Ok(self.load())
    }

    /// Remove the saved reference. The dictionary files belong to the user.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.entries.len() {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// Import a valid pair and return the checker for the updated selection.
    pub fn import(
        &mut self,
        source: DictionarySource,
    ) -> Result<(SpellChecker, Option<String>), String> {
        let source = self.validate_source(source, None)?;
        let mut checker = SpellChecker::default();
        source.add_to(&mut checker)?;
        self.entries.retain(|entry| {
            !entry.source.code.is_empty()
                || entry.source.aff != source.aff
                || entry.source.dic != source.dic
        });
        let error = self.load_into(&mut checker);
        self.entries.insert(
            0,
            DictionaryPreference {
                source,
                enabled: true,
            },
        );
        Ok((checker, error))
    }

    fn validate_source(
        &self,
        source: DictionarySource,
        edited: Option<usize>,
    ) -> Result<DictionarySource, String> {
        let source = DictionarySource::new(&source.name, &source.code, source.aff, source.dic)?;
        if self.entries.iter().enumerate().any(|(index, entry)| {
            Some(index) != edited && entry.source.code.eq_ignore_ascii_case(&source.code)
        }) {
            return Err(format!(
                "A dictionary with language code {} already exists.",
                source.code
            ));
        }
        Ok(source)
    }

    pub fn load(&self) -> (SpellChecker, Option<String>) {
        let mut checker = SpellChecker::default();
        let error = self.load_into(&mut checker);
        (checker, error)
    }

    fn load_into(&self, checker: &mut SpellChecker) -> Option<String> {
        let mut failures: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.enabled)
            .filter_map(|entry| {
                entry
                    .source
                    .add_to(checker)
                    .err()
                    .map(|error| format!("{}: {error}", entry.source.name))
            })
            .collect();
        failures.extend(
            bundled_dictionaries()
                .iter()
                .filter(|item| self.bundled_enabled(&item.locale))
                .filter_map(|item| {
                    item.add_to(checker)
                        .err()
                        .map(|error| format!("{}: {error}", item.name))
                }),
        );
        (!failures.is_empty()).then(|| failures.join("\n"))
    }
}

pub(super) fn default_bundled_locale(language: &str) -> Option<&'static str> {
    let language = language.trim();
    if language.is_empty() {
        return None;
    }
    let dictionaries = bundled_dictionaries();
    if let Some(item) = dictionaries
        .iter()
        .find(|item| item.locale.eq_ignore_ascii_case(language))
    {
        return Some(item.locale.as_str());
    }
    let alias = match language.to_ascii_lowercase().as_str() {
        "en" => "en-US",
        "pt" => "pt-BR",
        _ => "",
    };
    if !alias.is_empty()
        && let Some(item) = dictionaries.iter().find(|item| item.locale == alias)
    {
        return Some(item.locale.as_str());
    }
    let prefix = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    dictionaries
        .iter()
        .find(|item| {
            item.locale
                .split('-')
                .next()
                .is_some_and(|locale| locale.eq_ignore_ascii_case(&prefix))
        })
        .map(|item| item.locale.as_str())
}

pub(super) fn read_dictionary(path: &Path) -> Result<String, String> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let error = |error: std::io::Error| format!("{}: {error}", path.display());
    let file = std::fs::File::open(path).map_err(error)?;
    let mut contents = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut contents)
        .map_err(error)?;
    if contents.len() as u64 > MAX_BYTES {
        return Err(format!("{} exceeds 32 MiB.", path.display()));
    }
    Ok(contents)
}
