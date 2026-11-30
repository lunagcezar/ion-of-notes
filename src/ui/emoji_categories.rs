//! Emoji categories and localized CLDR descriptions (spec-168).
//!
//! The page-icon picker groups the existing emoji catalog into the same
//! categories as the reference picker. Descriptions come from the `emoji`
//! crate's CLDR annotations when the current locale has them (Portuguese and
//! English), with the existing English catalog as a deterministic fallback.

use egui_material_icons::{MaterialIcon, icons};

use crate::i18n;

use super::icon_catalog::Emoji;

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
    if let Some(emoji) = emoji::lookup_by_glyph::lookup(glyph) {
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
/// as a fallback. `eo` intentionally falls back to English because the CLDR
/// data shipped by the `emoji` crate has no Esperanto annotations.
pub fn localized_name(entry: &Emoji) -> String {
    localized_name_parts(entry.glyph, entry.name)
}

pub fn localized_name_parts(glyph: &str, fallback: &str) -> String {
    let locale = i18n::current_locale();
    let lang = if locale.starts_with("pt") { "pt" } else { "en" };
    if let Some(emoji) = emoji::lookup_by_glyph::lookup(glyph) {
        for candidate in [lang, "en"] {
            if let Some(annotation) = emoji.annotations.iter().find(|a| a.lang == candidate)
                && let Some(tts) = annotation.tts
            {
                return tts.to_string();
            }
        }
        return emoji.name.to_string();
    }
    fallback.to_string()
}
