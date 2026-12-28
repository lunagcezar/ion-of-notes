//! OS tray adapter shared by the desktop client and native server.

use std::io;
use std::sync::{Arc, mpsc};
use tray_icon::menu::{Menu, MenuEvent};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct NativeTray {
    icon: TrayIcon,
    events: mpsc::Receiver<String>,
}

pub const ACTIVATE: &str = "tray-activate";

impl NativeTray {
    pub fn new(
        title: &str,
        server: bool,
        menu: Menu,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let id = if server {
            "ion-of-notes-server"
        } else {
            "ion-of-notes-client"
        };
        let icon = TrayIconBuilder::new()
            .with_id(id)
            .with_title(title)
            .with_tooltip(title)
            .with_icon(product_icon(server)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(io::Error::other)?;
        let (send, events) = mpsc::channel::<String>();
        let notify = Arc::new(move |action: String| {
            if send.send(action).is_ok() {
                wake();
            }
        });
        let menu_notify = Arc::clone(&notify);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            menu_notify(event.id.0)
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                id: clicked,
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && clicked.as_ref() == id
            {
                notify(ACTIVATE.to_owned());
            }
        }));
        Ok(Self { icon, events })
    }

    pub fn take_events(&self) -> Vec<String> {
        self.events.try_iter().collect()
    }

    pub fn set_menu(&self, menu: Menu) {
        self.icon.set_menu(Some(Box::new(menu)));
    }
}

fn product_icon(server: bool) -> io::Result<Icon> {
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let background = (3..29).contains(&x) && (3..29).contains(&y);
            let mark = if server {
                (8..24).contains(&x) && [8..12, 14..18, 20..24].iter().any(|band| band.contains(&y))
            } else {
                ((8..12).contains(&x) || (21..25).contains(&x) || (x - y + 2_i32).abs() < 3)
                    && (8..24).contains(&y)
                    && (8..25).contains(&x)
            };
            rgba.extend(if mark {
                [250, 250, 255, 255]
            } else if !background {
                [0, 0, 0, 0]
            } else if server {
                [24, 109, 106, 255]
            } else {
                [51, 77, 157, 255]
            });
        }
    }
    Icon::from_rgba(rgba, 32, 32).map_err(io::Error::other)
}

/// The server has no UI event loop to dispatch Windows tray messages.
pub fn dispatch_messages() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
        };
        let mut message = MSG::default();
        // SAFETY: The message buffer is valid and this runs on the tray's owner thread.
        unsafe {
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_QUIT {
                    return false;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    true
}

pub fn open_browser(url: &url::Url) -> io::Result<()> {
    #[cfg(windows)]
    {
        let url: Vec<u16> = url.as_str().encode_utf16().chain([0]).collect();
        // SAFETY: url is NUL terminated and the default shell action opens it.
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as usize <= 32 {
            return Err(io::Error::other(
                "could not open server administration in the browser",
            ));
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut child = std::process::Command::new("xdg-open")
            .arg(url.as_str())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}
