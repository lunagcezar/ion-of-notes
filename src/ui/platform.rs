//! Platform file dialogs and clipboard adapters (desktop native vs Android stubs).
//!
//! Tablets use the same UI layout as the desktop, but native file dialogs and
//! clipboard APIs are desktop-only for now; Android returns explicit empty/
//! unavailable results instead of linking desktop-only crates.

use std::path::PathBuf;

#[cfg(feature = "desktop")]
pub(crate) fn pick_file(filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new();
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.pick_file()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn pick_file(_filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    None
}

#[cfg(feature = "desktop")]
pub(crate) fn pick_files(filters: &[(&str, &[&str])]) -> Vec<PathBuf> {
    let mut dialog = rfd::FileDialog::new();
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.pick_files().unwrap_or_default()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn pick_files(_filters: &[(&str, &[&str])]) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(feature = "desktop")]
pub(crate) fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(feature = "desktop")]
pub(crate) fn save_file(filters: &[(&str, &[&str])], default_name: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new();
    for (name, extensions) in filters {
        dialog = dialog.add_filter(*name, extensions);
    }
    dialog.set_file_name(default_name).save_file()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn save_file(_filters: &[(&str, &[&str])], _default_name: &str) -> Option<PathBuf> {
    None
}

#[cfg(feature = "desktop")]
pub(crate) fn clipboard_rgba() -> Result<Option<(usize, usize, Vec<u8>)>, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|error| format!("Clipboard unavailable: {error}"))?;
    match clipboard.get_image() {
        Ok(image) => Ok(Some((image.width, image.height, image.bytes.to_vec()))),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(format!("Could not read the clipboard image: {error}")),
    }
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn clipboard_rgba() -> Result<Option<(usize, usize, Vec<u8>)>, String> {
    Err("Clipboard image paste is not available on this target.".to_string())
}

#[cfg(feature = "desktop")]
pub(crate) fn clipboard_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn clipboard_text() -> Option<String> {
    None
}
