//! Emoji categories and localized CLDR descriptions (spec-168).
//!
//! The page-icon picker groups the existing emoji catalog into the same
//! categories as the reference picker. Emoji names use the bundled CLDR
//! annotations for Portuguese and English.

use egui_material_icons::{MaterialIcon, icons};
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::i18n;

use super::icon_catalog::Emoji;

struct Annotation {
    group: &'static str,
    english: &'static str,
    portuguese: &'static str,
}

static ANNOTATIONS: LazyLock<HashMap<&str, Annotation>> = LazyLock::new(|| {
    include_str!("emoji_data/annotations.tsv")
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let glyph = fields.next().expect("emoji glyph");
            let annotation = Annotation {
                group: fields.next().expect("emoji group"),
                english: fields.next().expect("English emoji name"),
                portuguese: fields
                    .next()
                    .expect("Portuguese emoji name or fallback marker"),
            };
            (glyph, annotation)
        })
        .collect()
});

/// One section in the emoji picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmojiCategory {
    Recent,
    People,
    Animals,
    Food,
    Activity,
    Travel,
    Objects,
    Symbols,
    Flags,
    Custom,
}

impl EmojiCategory {
    pub fn all() -> &'static [EmojiCategory] {
        &[
            EmojiCategory::Recent,
            EmojiCategory::People,
            EmojiCategory::Animals,
            EmojiCategory::Food,
            EmojiCategory::Activity,
            EmojiCategory::Travel,
            EmojiCategory::Objects,
            EmojiCategory::Symbols,
            EmojiCategory::Flags,
            EmojiCategory::Custom,
        ]
    }

    pub fn label(self) -> String {
        let key = match self {
            EmojiCategory::Recent => "emoji_recent",
            EmojiCategory::People => "emoji_people",
            EmojiCategory::Animals => "emoji_animals",
            EmojiCategory::Food => "emoji_food",
            EmojiCategory::Activity => "emoji_activity",
            EmojiCategory::Travel => "emoji_travel",
            EmojiCategory::Objects => "emoji_objects",
            EmojiCategory::Symbols => "emoji_symbols",
            EmojiCategory::Flags => "emoji_flags",
            EmojiCategory::Custom => "emoji_custom",
        };
        i18n::t(key)
    }

    pub fn icon(self) -> MaterialIcon {
        match self {
            EmojiCategory::Recent => icons::ICON_HISTORY,
            EmojiCategory::People => icons::ICON_EMOJI_EMOTIONS,
            EmojiCategory::Animals => icons::ICON_PETS,
            EmojiCategory::Food => icons::ICON_RESTAURANT,
            EmojiCategory::Activity => icons::ICON_SPORTS_SOCCER,
            EmojiCategory::Travel => icons::ICON_FLIGHT,
            EmojiCategory::Objects => icons::ICON_LIGHTBULB,
            EmojiCategory::Symbols => icons::ICON_CHECK_CIRCLE,
            EmojiCategory::Flags => icons::ICON_FLAG,
            EmojiCategory::Custom => icons::ICON_ADD,
        }
    }
}

/// The category for a catalog entry. The CLDR group is authoritative; the
/// keyword fallback covers generated skin-tone variants that are not in the
/// CLDR table.
pub fn category_for(entry: &Emoji) -> EmojiCategory {
    category_for_parts(entry.glyph, entry.name, entry.keywords)
}

pub fn category_for_parts(glyph: &str, name: &str, keywords: &str) -> EmojiCategory {
    if let Some(emoji) = ANNOTATIONS.get(glyph) {
        return match emoji.group {
            "Smileys & Emotion" | "People & Body" => EmojiCategory::People,
            "Animals & Nature" => EmojiCategory::Animals,
            "Food & Drink" => EmojiCategory::Food,
            "Activities" => EmojiCategory::Activity,
            "Travel & Places" => EmojiCategory::Travel,
            "Objects" => EmojiCategory::Objects,
            "Symbols" => EmojiCategory::Symbols,
            "Flags" => EmojiCategory::Flags,
            _ => EmojiCategory::Objects,
        };
    }
    let text = format!("{name} {keywords}");
    if text.contains("flag") || text.contains("country") {
        EmojiCategory::Flags
    } else if text.contains("animal") || text.contains("nature") {
        EmojiCategory::Animals
    } else if text.contains("food") || text.contains("drink") {
        EmojiCategory::Food
    } else if text.contains("sport") || text.contains("activity") {
        EmojiCategory::Activity
    } else if text.contains("travel") || text.contains("place") {
        EmojiCategory::Travel
    } else if text.contains("symbol") || text.contains("sign") {
        EmojiCategory::Symbols
    } else {
        EmojiCategory::People
    }
}

/// The emoji description in the current locale, with the English catalog name
/// as a fallback. Esperanto uses the English annotations.
pub fn localized_name(entry: &Emoji) -> String {
    localized_name_parts(entry.glyph, entry.name)
}

pub fn localized_name_parts(glyph: &str, fallback: &str) -> String {
    let Some(annotation) = ANNOTATIONS.get(glyph) else {
        return fallback.to_owned();
    };
    if i18n::current_locale().starts_with("pt") && annotation.portuguese != "-" {
        annotation.portuguese.to_owned()
    } else {
        annotation.english.to_owned()
    }
}
