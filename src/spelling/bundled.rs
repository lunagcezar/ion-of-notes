//! Runtime resolution of the versioned Hunspell data.

use super::{SpellChecker, preferences::read_dictionary};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Display and lookup information for one read-only bundled dictionary.
#[derive(Debug, Deserialize)]
pub struct BundledDictionary {
    pub locale: String,
    pub name: String,
    path: String,
}

pub fn bundled_dictionaries() -> &'static [BundledDictionary] {
    #[derive(Deserialize)]
    struct Manifest {
        dictionaries: Vec<BundledDictionary>,
    }
    static CATALOG: OnceLock<Manifest> = OnceLock::new();
    &CATALOG
        .get_or_init(|| {
            let mut manifest: Manifest =
                serde_json::from_str(include_str!("../../vendor/dictionaries/manifest.json"))
                    .expect("the checked-in dictionary manifest is valid");
            manifest.dictionaries.sort_by(|left, right| {
                left.name
                    .to_lowercase()
                    .cmp(&right.name.to_lowercase())
                    .then_with(|| left.locale.cmp(&right.locale))
            });
            manifest
        })
        .dictionaries
}

impl BundledDictionary {
    pub(super) fn add_to(&self, checker: &mut SpellChecker) -> Result<(), String> {
        let mut roots = Vec::new();
        if let Ok(executable) = std::env::current_exe()
            && let Some(bin) = executable.parent()
        {
            roots.push(bin.join("dictionaries"));
            roots.push(bin.join("vendor").join("dictionaries"));
            roots.push(bin.join("../share/ion-of-notes/dictionaries"));
            roots.push(bin.join("../share/ion-of-notes/vendor/dictionaries"));
        }
        roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vendor/dictionaries"));
        let folder = roots
            .into_iter()
            .map(|root| root.join(&self.path))
            .find(|folder| folder.join("index.aff").is_file() && folder.join("index.dic").is_file())
            .ok_or_else(|| format!("Bundled dictionary files are missing for {}.", self.locale))?;
        let mut aff = read_dictionary(&folder.join("index.aff"))?;
        let mut dic = read_dictionary(&folder.join("index.dic"))?;
        // Adapt malformed upstream records in memory, preserving all shipped source bytes.
        match self.path.as_str() {
            "da" => {
                for head in ["A/S", "c/o", "I/S"] {
                    dic = dic.replace(
                        &format!("\"{head}\""),
                        &format!("\"{}\"", head.replace('/', "\\/")),
                    );
                }
            }
            "gl" => {
                dic = dic.replace(
                    "tumbar/200,201,220,221,2iñer30,231",
                    "tumbar/200,201,220,221,231",
                )
            }
            "ia" => aff = aff.replace("[oiyu]]", "[oiyu]"),
            "la" => aff = aff.replace("\nSFK k ", "\nSFX k "),
            _ => {}
        }
        checker.add(&aff, &dic)
    }
}
