//! Visual constants, typography and theme application (SRP: all colors, fonts
//! and spacing live in one place, NFR-06).

use crate::model::BlockKind;
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// True once a strong display face has been registered with egui.
static STRONG_FONT: AtomicBool = AtomicBool::new(false);
static FONTS_INSTALLED: AtomicBool = AtomicBool::new(false);

/// All colors and visual constants live here (NFR-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The custom window chrome (tab strip) above the sidebar and page.
    pub chrome: Color32,
    pub sidebar: Color32,
    pub content: Color32,
    pub topbar: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub danger: Color32,
    pub callout: Color32,
    pub code_bg: Color32,
    pub icon_bg: Color32,
    /// Whether this palette is the dark theme.
    pub dark: bool,
    pub chip_text: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            chrome: Color32::from_rgb(247, 247, 245),
            sidebar: Color32::from_rgb(247, 247, 245),
            content: Color32::from_rgb(255, 255, 255),
            topbar: Color32::from_rgb(255, 255, 255),
            text: Color32::from_rgb(55, 53, 47),
            muted: Color32::from_rgb(155, 154, 151),
            hover: Color32::from_rgb(239, 239, 237),
            selected: Color32::from_rgb(228, 228, 225),
            border: Color32::from_rgb(233, 233, 231),
            accent: Color32::from_rgb(35, 131, 226),
            danger: Color32::from_rgb(172, 44, 56),
            callout: Color32::from_rgb(241, 241, 239),
            code_bg: Color32::from_rgb(246, 246, 244),
            icon_bg: Color32::from_rgb(238, 238, 236),
            chip_text: Color32::from_rgb(55, 53, 47),
            dark: false,
        }
    }

    pub fn dark() -> Self {
        Self {
            // The tab strip is a touch lighter than the near-black page.
            chrome: Color32::from_rgb(28, 28, 28),
            sidebar: Color32::from_rgb(32, 32, 32),
            content: Color32::from_rgb(25, 25, 25),
            topbar: Color32::from_rgb(28, 28, 28),
            text: Color32::from_rgb(233, 233, 231),
            muted: Color32::from_rgb(138, 138, 136),
            hover: Color32::from_rgb(48, 48, 48),
            selected: Color32::from_rgb(58, 58, 58),
            border: Color32::from_rgb(58, 58, 58),
            accent: Color32::from_rgb(42, 128, 225),
            danger: Color32::from_rgb(192, 64, 77),
            callout: Color32::from_rgb(42, 42, 42),
            code_bg: Color32::from_rgb(36, 36, 36),
            icon_bg: Color32::from_rgb(48, 48, 48),
            chip_text: Color32::from_rgb(230, 230, 228),
            dark: true,
        }
    }

    pub fn for_theme(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub(super) fn with_high_contrast(mut self, enabled: bool) -> Self {
        if enabled {
            self.muted = self.text;
            self.border = if self.dark {
                Color32::GRAY
            } else {
                Color32::DARK_GRAY
            };
        }
        self
    }
}

/// Stable chip colors for the three known statuses plus a neutral fallback.
pub fn status_color(status: &str) -> Color32 {
    match status {
        "Done" => Color32::from_rgb(219, 237, 219),
        "In progress" => Color32::from_rgb(253, 236, 200),
        "Not started" => Color32::from_rgb(227, 226, 224),
        _ => Color32::from_rgb(211, 229, 239),
    }
}

/// Named inline text colors offered by the selection toolbar (spec-158).
pub const TEXT_COLOR_NAMES: &[&str] = &[
    "default", "gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red",
];

/// Resolve a stored text color name for the current theme.
pub fn text_color(name: &str, dark: bool) -> Color32 {
    match (name, dark) {
        ("gray", false) => Color32::from_rgb(120, 119, 116),
        ("gray", true) => Color32::from_rgb(155, 154, 151),
        ("brown", false) => Color32::from_rgb(159, 107, 83),
        ("brown", true) => Color32::from_rgb(186, 133, 111),
        ("orange", false) => Color32::from_rgb(217, 115, 13),
        ("orange", true) => Color32::from_rgb(245, 147, 66),
        ("yellow", false) => Color32::from_rgb(203, 145, 47),
        ("yellow", true) => Color32::from_rgb(230, 180, 80),
        ("green", false) => Color32::from_rgb(68, 131, 97),
        ("green", true) => Color32::from_rgb(92, 168, 126),
        ("blue", false) => Color32::from_rgb(51, 126, 169),
        ("blue", true) => Color32::from_rgb(85, 155, 214),
        ("purple", false) => Color32::from_rgb(144, 101, 176),
        ("purple", true) => Color32::from_rgb(174, 128, 208),
        ("pink", false) => Color32::from_rgb(193, 76, 138),
        ("pink", true) => Color32::from_rgb(224, 108, 168),
        ("red", false) => Color32::from_rgb(212, 76, 71),
        ("red", true) => Color32::from_rgb(238, 108, 103),
        (_, false) => Palette::light().text,
        (_, true) => Palette::dark().text,
    }
}

/// Slash-command options. The divider is intentionally excluded (it has no text).
pub fn block_menu_options() -> Vec<(BlockKind, &'static str)> {
    BlockKind::all()
        .iter()
        .filter(|kind| !kind.is_divider())
        .map(|kind| (*kind, kind.label()))
        .collect()
}

/// Shorten a page title so it fits one tab in the top strip.
pub fn tab_title(title: &str) -> String {
    const MAX_CHARS: usize = 22;
    let chars: Vec<char> = title.chars().collect();
    if chars.len() <= MAX_CHARS {
        return title.to_string();
    }
    let head: String = chars[..MAX_CHARS].iter().collect();
    format!("{head}…")
}

/// Register a bold system face for titles and headings. Called once; the rest
/// of the app keeps the (regular) proportional family for body copy.
///
/// The original uses a clean, fairly heavy UI sans on Windows, so Segoe UI is
/// used when present. Nothing is read from the reconstructed program; these are
/// operating-system font files. If they are absent, egui's built-in fonts are
/// used and `strong_font` falls back to the proportional family.
pub fn install_fonts(ctx: &egui::Context) {
    if FONTS_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let regular = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok();
    let bold = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf").ok();
    // Segoe UI Symbol / Emoji supply glyphs for page icons on Windows
    // (spec-013/014). Other platforms, including Android, fall back to egui's
    // bundled monochrome emoji fonts enabled by the `monochrome_emoji_fonts`
    // feature (spec 0676).
    let symbol = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf").ok();
    let emoji = std::fs::read(r"C:\Windows\Fonts\seguiemj.ttf").ok();
    // Android exposes NotoColorEmoji in the system fonts; epaint rasterizes
    // its color bitmap glyphs. Older/unsupported glyphs fall back to the
    // bundled monochrome fonts enabled by `monochrome_emoji_fonts`.
    let android_color_emoji = if cfg!(target_os = "android") {
        [
            "/system/fonts/NotoColorEmoji.ttf",
            "/system/fonts/NotoColorEmoji-Regular.ttf",
        ]
        .into_iter()
        .find_map(|path| std::fs::read(path).ok())
    } else {
        None
    };
    let android_text_fonts: Vec<(&str, Vec<u8>)> = if cfg!(target_os = "android") {
        [
            ("android-sans", "/system/fonts/DroidSans.ttf"),
            ("android-runic", "/system/fonts/NotoSansRunic-Regular.ttf"),
            (
                "android-symbols",
                "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
            ),
            (
                "android-symbols2",
                "/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf",
            ),
        ]
        .into_iter()
        .filter_map(|(name, path)| std::fs::read(path).ok().map(|bytes| (name, bytes)))
        .collect()
    } else {
        Vec::new()
    };
    let serif = std::fs::read(r"C:\Windows\Fonts\times.ttf").ok();

    let mut defs = FontDefinitions::default();
    if let Some(bytes) = regular {
        defs.font_data.insert(
            "ui-regular".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui-regular".to_owned());
    }
    if let Some(bytes) = bold {
        let fallback_chain = defs
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        defs.font_data.insert(
            "ui-strong".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        let strong = defs
            .families
            .entry(FontFamily::Name("Strong".into()))
            .or_default();
        strong.insert(0, "ui-strong".to_owned());
        strong.extend(fallback_chain);
        STRONG_FONT.store(true, Ordering::SeqCst);
    }
    if let Some(bytes) = emoji {
        defs.font_data
            .insert("ui-emoji".to_owned(), Arc::new(FontData::from_owned(bytes)));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("ui-emoji".to_owned());
    }
    if let Some(bytes) = symbol {
        defs.font_data.insert(
            "ui-symbol".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("ui-symbol".to_owned());
    }
    for (name, bytes) in android_text_fonts {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let chain = defs.families.entry(family).or_default();
            let index = chain
                .iter()
                .position(|existing| existing == "egui-icons")
                .unwrap_or(0);
            chain.insert(index, name.to_owned());
        }
    }
    if let Some(bytes) = android_color_emoji {
        defs.font_data.insert(
            "android-emoji".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let chain = defs.families.entry(family).or_default();
            if let Some(index) = chain.iter().position(|name| name == "NotoEmoji-Regular") {
                chain.insert(index, "android-emoji".to_owned());
            } else {
                chain.push("android-emoji".to_owned());
            }
        }
    }
    if let Some(bytes) = serif {
        defs.font_data
            .insert("ui-serif".to_owned(), Arc::new(FontData::from_owned(bytes)));
        // Fall back to the installed UI face for glyphs Times lacks.
        let fallback = defs
            .families
            .get(&FontFamily::Proportional)
            .and_then(|v| v.first())
            .cloned();
        let serif_family = defs
            .families
            .entry(FontFamily::Name("Serif".into()))
            .or_default();
        serif_family.push("ui-serif".to_owned());
        if let Some(name) = fallback {
            serif_family.push(name);
        }
    }
    ctx.set_fonts(defs);
    // Every chrome glyph comes from the Material Symbols package (spec-164).
    // Registering it after `set_fonts` keeps the icon family alongside the UI
    // faces instead of being overwritten by the next theme application.
    egui_material_icons::initialize(ctx);
}

/// A bold font id for page titles and section headings.
pub fn strong_font(size: f32) -> FontId {
    if STRONG_FONT.load(Ordering::SeqCst) {
        FontId::new(size, FontFamily::Name("Strong".into()))
    } else {
        FontId::proportional(size)
    }
}

pub(super) fn apply_theme(ctx: &egui::Context, dark: bool, high_contrast: bool) {
    install_fonts(ctx);
    let palette = Palette::for_theme(dark).with_high_contrast(high_contrast);
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = palette.content;
    visuals.window_fill = palette.content;
    visuals.menu_corner_radius = egui::CornerRadius::same(crate::ui::constants::POPOVER_RADIUS);
    visuals.override_text_color = Some(palette.text);
    visuals.weak_text_color = Some(palette.muted);
    visuals.faint_bg_color = palette.hover;
    visuals.code_bg_color = palette.code_bg;
    visuals.text_edit_bg_color = Some(palette.hover);
    visuals.widgets.hovered.weak_bg_fill = palette.hover;
    visuals.widgets.active.weak_bg_fill = palette.selected;
    visuals.widgets.noninteractive.bg_stroke.color = palette.border;
    ctx.set_visuals_of(theme, visuals);
    ctx.style_mut_of(theme, |style| {
        style.spacing.menu_margin = egui::Margin::same(crate::ui::constants::POPOVER_PADDING as i8);
    });
}
