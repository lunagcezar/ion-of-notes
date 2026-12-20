//! Platform file dialogs and clipboard adapters (desktop native vs Android stubs).
//!
//! Tablets use the same UI layout as the desktop, but native file dialogs and
//! clipboard APIs are desktop-only for now; Android returns explicit empty/
//! unavailable results instead of linking desktop-only crates.

use crate::app::platform::Platform;
use std::path::PathBuf;

fn capabilities() -> crate::app::platform::PlatformCapabilities {
    Platform::current().capabilities()
}

#[cfg(feature = "desktop")]
pub(crate) fn pick_file(filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    if !capabilities().file_dialogs {
        return None;
    }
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
    if !capabilities().file_dialogs {
        return Vec::new();
    }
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
    if !capabilities().file_dialogs {
        return None;
    }
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(feature = "desktop")]
pub(crate) fn save_file(filters: &[(&str, &[&str])], default_name: &str) -> Option<PathBuf> {
    if !capabilities().file_dialogs {
        return None;
    }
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

/// Open a validated, locally staged video file with the OS media handler.
pub(crate) fn open_video_file(path: &std::path::Path) -> Result<(), String> {
    if !capabilities().external_video_player {
        return Err(crate::i18n::t("video_player_unavailable"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
            value.encode_wide().chain(std::iter::once(0)).collect()
        }
        let operation = wide(std::ffi::OsStr::new("open"));
        let file = wide(path.as_os_str());
        // SAFETY: both UTF-16 buffers are NUL-terminated and outlive the call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (result as isize) <= 32 {
            return Err(format!("ShellExecuteW error {}", result as isize));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
    #[cfg(target_os = "android")]
    {
        let _ = path;
        Err(crate::i18n::t("video_player_unavailable"))
    }
}

#[cfg(feature = "desktop")]
pub(crate) fn clipboard_rgba() -> Result<Option<(usize, usize, Vec<u8>)>, String> {
    if !capabilities().clipboard_images {
        return Err("Clipboard image paste is not available on this target.".to_string());
    }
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
    if !capabilities().clipboard_text {
        return None;
    }
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn clipboard_text() -> Option<String> {
    None
}
