//! Local spelling for text that can contain more than one language.

use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

mod preferences;
pub use preferences::{DictionaryPreferences, DictionarySource};
mod bundled;
pub use bundled::{BundledDictionary, bundled_dictionaries};

#[derive(Default)]
pub struct SpellChecker {
    dictionaries: Vec<spellbook::Dictionary>,
}

impl SpellChecker {
    pub fn add(&mut self, aff: &str, dic: &str) -> Result<(), String> {
        self.dictionaries
            .push(spellbook::Dictionary::new(aff, dic).map_err(|error| error.to_string())?);
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.dictionaries.is_empty()
    }

    pub fn errors(&self, text: &str) -> Vec<Range<usize>> {
        if self.is_empty() {
            return Vec::new();
        }
        text.split_word_bound_indices()
            .filter(|(_, token)| !token.contains(char::is_whitespace))
            .map(|(start, _)| start)
            .filter_map(|start| {
                // Inspect each non-whitespace span once so URLs and addresses
                // stay out of the word-level dictionary checks.
                let chunk = &text[start..];
                if start > 0 && !text[..start].ends_with(char::is_whitespace) {
                    return None;
                }
                let chunk = chunk.split_whitespace().next()?;
                Some((start, chunk))
            })
            .filter(|(_, chunk)| {
                !chunk.contains("://") && !chunk.starts_with("www.") && !chunk.contains('@')
            })
            .flat_map(|(offset, chunk)| {
                chunk
                    .unicode_word_indices()
                    .map(move |(start, word)| (offset + start, word))
            })
            .filter(|(_, word)| {
                word.chars().any(char::is_alphabetic)
                    && !word.chars().any(char::is_numeric)
                    && word.len() <= spellbook::MAX_WORD_LEN
                    && !self
                        .dictionaries
                        .iter()
                        .any(|dictionary| dictionary.check(word))
            })
            .map(|(start, word)| start..start + word.len())
            .collect()
    }

    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut results = Vec::new();
        for dictionary in &self.dictionaries {
            let mut suggestions = Vec::new();
            dictionary.suggest(word, &mut suggestions);
            for suggestion in suggestions {
                if !results.contains(&suggestion) {
                    results.push(suggestion);
                    if results.len() == 8 {
                        return results;
                    }
                }
            }
        }
        results
    }
}
