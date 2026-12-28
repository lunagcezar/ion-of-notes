//! Install or remove the current user's native login entry.

use std::io;

pub(super) fn set_enabled(enabled: bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
        };
        let key: Vec<_> = r"Software\Microsoft\Windows\CurrentVersion\Run"
            .encode_utf16()
            .chain([0])
            .collect();
        let name: Vec<_> = "ion-of-notes".encode_utf16().chain([0]).collect();
        let status = if enabled {
            let path = std::env::current_exe()?;
            let value: Vec<_> = [u16::from(b'"')]
                .into_iter()
                .chain(path.as_os_str().encode_wide())
                .chain("\" --login-start".encode_utf16())
                .chain([0])
                .collect();
            // SAFETY: The key and name are NUL terminated and the byte length includes the terminator.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                )
            }
        } else {
            // SAFETY: Both strings are NUL terminated and live through the call.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
        };
        match status {
            ERROR_SUCCESS => Ok(()),
            ERROR_FILE_NOT_FOUND if !enabled => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::{fs, path::PathBuf};
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .ok_or_else(|| io::Error::other("no user configuration directory"))?;
        let dir = config.join("autostart");
        let entry = dir.join("ion-of-notes.desktop");
        if !enabled {
            return match fs::remove_file(entry) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        let executable = std::env::current_exe()?;
        let executable = executable
            .to_str()
            .ok_or_else(|| io::Error::other("non-UTF-8 executable path"))?;
        if executable.contains(['\r', '\n']) {
            return Err(io::Error::other("executable path contains a newline"));
        }
        let escaped = executable
            .replace('\\', r"\\\\")
            .replace('"', r#"\\""#)
            .replace('`', r"\\`")
            .replace('$', r"\\$")
            .replace('%', "%%");
        fs::create_dir_all(&dir)?;
        let temporary = dir.join(format!(".ion-of-notes-{}.tmp", uuid::Uuid::new_v4()));
        let contents = format!(
            "[Desktop Entry]\nType=Application\nName=ion-of-notes\nExec=\"{escaped}\" --login-start\n"
        );
        let result = fs::write(&temporary, contents).and_then(|()| fs::rename(&temporary, entry));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}
