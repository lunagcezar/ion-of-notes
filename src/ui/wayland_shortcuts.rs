//! Wayland global hotkeys through the desktop portal.

use std::{io, sync::mpsc, time::Duration};

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;
use global_hotkey::hotkey::{HotKey, Modifiers};
use tokio::sync::oneshot;

use super::native_launcher::LauncherPanel;

pub(super) struct WaylandShortcuts {
    stop: Option<oneshot::Sender<()>>,
    events: mpsc::Receiver<Result<LauncherPanel, String>>,
}

impl WaylandShortcuts {
    pub(super) fn start(
        ctx: &egui::Context,
        search: HotKey,
        assistant: HotKey,
    ) -> io::Result<Self> {
        let (stop, stopped) = oneshot::channel();
        let (send, events) = mpsc::channel();
        let ctx = ctx.clone();
        let shortcuts = [
            NewShortcut::new("search", crate::i18n::ui_text("Command search"))
                .preferred_trigger(trigger(search).as_str()),
            NewShortcut::new("assistant", crate::i18n::ui_text("AI assistant"))
                .preferred_trigger(trigger(assistant).as_str()),
        ];
        std::thread::Builder::new()
            .name("wayland-shortcuts".into())
            .spawn(move || {
                let publish = |event| {
                    let _ = send.send(event);
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                };
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| error.to_string())
                    .and_then(|runtime| {
                        runtime
                            .block_on(run(&shortcuts, stopped, &publish))
                            .map_err(|error| error.to_string())
                    });
                if let Err(error) = result {
                    publish(Err(error));
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            events,
        })
    }

    pub(super) fn events(&self) -> impl Iterator<Item = Result<LauncherPanel, String>> + '_ {
        self.events.try_iter()
    }
}

impl Drop for WaylandShortcuts {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn run(
    shortcuts: &[NewShortcut],
    mut stopped: oneshot::Receiver<()>,
    publish: &impl Fn(Result<LauncherPanel, String>),
) -> Result<(), ashpd::Error> {
    let (portal, session) = tokio::select! {
        _ = &mut stopped => return Ok(()),
        result = async {
            let portal = GlobalShortcuts::new().await?;
            let session = portal.create_session(Default::default()).await?;
            Ok::<_, ashpd::Error>((portal, session))
        } => result?,
    };
    let result = tokio::select! {
        _ = &mut stopped => Ok(()),
        result = async {
            // ashpd serializes the session as its D-Bus object path.
            let handle = serde_json::to_value(&session).map_err(io::Error::other)?;
            portal.bind_shortcuts(&session, shortcuts, None, Default::default()).await?.response()?;
            let mut activated = std::pin::pin!(portal.receive_activated().await?);
            while let Some(event) = activated.next().await {
                if handle.as_str() != Some(event.session_handle().as_str()) {
                    continue;
                }
                match event.shortcut_id() {
                    "search" => publish(Ok(LauncherPanel::Search)),
                    "assistant" => publish(Ok(LauncherPanel::Assistant)),
                    _ => {}
                }
            }
            Ok(())
        } => result,
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), session.close()).await;
    result
}

fn trigger(hotkey: HotKey) -> String {
    let mut prefix = String::new();
    for (modifier, label) in [
        (Modifiers::CONTROL, "CTRL+"),
        (Modifiers::SHIFT, "SHIFT+"),
        (Modifiers::ALT, "ALT+"),
        (Modifiers::SUPER, "SUPER+"),
    ] {
        if hotkey.mods.contains(modifier) {
            prefix.push_str(label);
        }
    }
    let key = hotkey.key.to_string();
    if let Some(letter) = key.strip_prefix("Key") {
        prefix.push_str(&letter.to_ascii_lowercase());
    } else {
        prefix.push_str(
            key.strip_prefix("Digit")
                .or_else(|| key.strip_prefix("Arrow"))
                .unwrap_or(&key),
        );
    }
    prefix
}
