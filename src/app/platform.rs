//! Shared platform capability boundary for desktop and Android targets (spec-398).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Desktop,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub file_dialogs: bool,
    pub clipboard_images: bool,
    pub clipboard_text: bool,
    pub external_video_player: bool,
    pub native_credential_store: bool,
    pub custom_window_chrome: bool,
    pub keyboard_shortcuts: bool,
    pub touch_input: bool,
    pub soft_keyboard: bool,
    pub screen_reader: bool,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "android") {
            Self::Android
        } else {
            Self::Desktop
        }
    }

    pub fn capabilities(self) -> PlatformCapabilities {
        match self {
            Self::Desktop => PlatformCapabilities {
                file_dialogs: true,
                clipboard_images: true,
                clipboard_text: true,
                external_video_player: true,
                native_credential_store: true,
                custom_window_chrome: true,
                keyboard_shortcuts: true,
                touch_input: false,
                soft_keyboard: false,
                screen_reader: true,
            },
            Self::Android => PlatformCapabilities {
                file_dialogs: false,
                clipboard_images: false,
                clipboard_text: false,
                external_video_player: false,
                native_credential_store: false,
                custom_window_chrome: false,
                keyboard_shortcuts: false,
                touch_input: true,
                soft_keyboard: true,
                screen_reader: true,
            },
        }
    }
}

/// Adapter-neutral input properties used by Android verification and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputProfile {
    pub touch: bool,
    pub soft_keyboard: bool,
    pub physical_keyboard: bool,
    pub screen_reader: bool,
}

impl InputProfile {
    pub fn for_platform(platform: Platform) -> Self {
        let capabilities = platform.capabilities();
        Self {
            touch: capabilities.touch_input,
            soft_keyboard: capabilities.soft_keyboard,
            physical_keyboard: platform == Platform::Desktop,
            screen_reader: capabilities.screen_reader,
        }
    }
}

/// Whether a logical control size meets the tablet touch-target minimum.
pub fn touch_target_satisfied(size: f32) -> bool {
    size >= MIN_TOUCH_TARGET
}

/// Logical minimum touch target used by tablet verification.
pub const MIN_TOUCH_TARGET: f32 = 44.0;

/// Native lifecycle events that affect persistence ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleEvent {
    Foreground,
    Background,
    Terminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleAction {
    None,
    FlushPending,
}

/// Decide whether pending edits must be acknowledged before leaving the frame.
pub fn lifecycle_action(
    event: LifecycleEvent,
    pending_edits: bool,
    platform: Platform,
) -> LifecycleAction {
    if !pending_edits {
        return LifecycleAction::None;
    }
    match (event, platform) {
        (LifecycleEvent::Background | LifecycleEvent::Terminate, _) => {
            LifecycleAction::FlushPending
        }
        (LifecycleEvent::Foreground, _) => LifecycleAction::None,
    }
}

/// Profile paths under an Android app data directory or any explicit root.
pub fn profile_paths(data_root: &Path) -> (PathBuf, PathBuf) {
    let profile = data_root.join("ion-of-notes");
    (profile.join("workspace.json"), profile.join("collab.json"))
}

/// Create and validate the private application data directory.
///
/// A path that is a file or symlink is rejected instead of being followed.
pub fn prepare_data_directory(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => return Ok(()),
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "application data path must be a regular directory",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(path)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "application data path must be a regular directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
