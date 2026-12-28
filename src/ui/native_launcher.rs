//! Native launcher entry points and deferred viewports.

use std::{
    io,
    sync::{Mutex, mpsc},
};

use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::app::native_tray::{ACTIVATE, NativeTray};
use crate::i18n::ui_text;
use crate::lock::LockExt;
use crate::ui::commands::{AiCommand, Command, SearchCommand};
use crate::ui::device_preferences::DevicePreferences;

use super::{
    ai_chat::{AiChat, AssistantStatus},
    app::IonOfNotesApp,
    palette::Palette,
    view::ViewState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LauncherPanel {
    Search,
    Assistant,
}

pub(super) struct LauncherWindow {
    panel: LauncherPanel,
    id: egui::ViewportId,
    send: mpsc::Sender<LauncherInput>,
    receive: mpsc::Receiver<LauncherInput>,
}

impl LauncherWindow {
    fn new(panel: LauncherPanel) -> Self {
        let (send, receive) = mpsc::channel();
        Self {
            panel,
            id: egui::ViewportId::from_hash_of(uuid::Uuid::new_v4()),
            send,
            receive,
        }
    }
}

#[derive(Default)]
struct LauncherInput {
    close: bool,
    draft: Option<String>,
    consumed_focus: bool,
    commands: Vec<Command>,
}

#[allow(clippy::large_enum_variant)]
enum LauncherContent {
    Search {
        workspace: crate::model::Workspace,
        view: Box<ViewState>,
    },
    Assistant {
        chat: Mutex<AiChat>,
        status: AssistantStatus,
        mode: super::AiApprovalMode,
        enter_new_line: bool,
    },
}

impl LauncherContent {
    fn render(&self, ui: &mut egui::Ui, palette: &Palette) -> LauncherInput {
        let ctx = ui.ctx();
        if ctx.input(|input| input.viewport().close_requested()) {
            return LauncherInput {
                close: true,
                ..Default::default()
            };
        }
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, palette.content);
        let mut input = LauncherInput::default();
        match self {
            Self::Search { workspace, view } => {
                super::dialogs::render_search(ctx, workspace, view, palette, &mut input.commands);
            }
            Self::Assistant {
                chat,
                status,
                mode,
                enter_new_line,
            } => {
                let mut chat = chat.lock_or_log();
                let draft = chat.draft.clone();
                let focus = chat.focus_input;
                super::ai_chat::render_assistant(
                    ctx,
                    &mut chat,
                    status,
                    *mode,
                    *enter_new_line,
                    palette,
                    &mut input.commands,
                );
                if draft != chat.draft {
                    input.draft = Some(chat.draft.clone());
                }
                input.consumed_focus = focus && !chat.focus_input;
            }
        }
        input
    }
}

#[derive(Clone, PartialEq, Eq)]
struct LaunchSettings {
    enabled: bool,
    search: String,
    assistant: String,
    login: bool,
    background: bool,
    language: String,
}

impl From<&DevicePreferences> for LaunchSettings {
    fn from(device: &DevicePreferences) -> Self {
        Self {
            enabled: device.quick_search,
            search: device.command_shortcut.clone(),
            assistant: device.assistant_shortcut.clone(),
            login: device.open_at_login,
            background: device.background_at_login,
            language: device.language.clone(),
        }
    }
}

pub(super) struct NativeLauncher {
    tray: Option<NativeTray>,
    settings: Option<LaunchSettings>,
    manager: Option<GlobalHotKeyManager>,
    events: mpsc::Receiver<u32>,
    registered: [Option<HotKey>; 2],
    #[cfg(target_os = "linux")]
    wayland: Option<super::wayland_shortcuts::WaylandShortcuts>,
}

pub(super) fn parse_shortcut(text: &str) -> Result<HotKey, String> {
    let hotkey = text.parse::<HotKey>().map_err(|error| error.to_string())?;
    if hotkey.mods.is_empty() {
        return Err(ui_text("Use at least one modifier for a global shortcut."));
    }
    Ok(hotkey)
}

impl NativeLauncher {
    fn new(ctx: &egui::Context, device: &DevicePreferences) -> (Self, Option<io::Error>) {
        let wake = ctx.clone();
        let (tray, error) = match client_menu(&device.into()).and_then(|menu| {
            NativeTray::new("ion-of-notes", false, menu, move || {
                wake.request_repaint_of(egui::ViewportId::ROOT)
            })
        }) {
            Ok(tray) => (Some(tray), None),
            Err(error) => (None, Some(error)),
        };
        let wake = ctx.clone();
        let (send, events) = mpsc::channel();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed && send.send(event.id).is_ok() {
                wake.request_repaint_of(egui::ViewportId::ROOT);
            }
        }));
        (
            Self {
                tray,
                settings: None,
                manager: None,
                events,
                registered: [None; 2],
                #[cfg(target_os = "linux")]
                wayland: None,
            },
            error,
        )
    }

    fn sync(&mut self, device: &DevicePreferences, _ctx: &egui::Context) -> Result<(), String> {
        let next = LaunchSettings::from(device);
        let refresh_hotkeys = self.settings.as_ref().is_none_or(|old| {
            (old.enabled, &old.search, &old.assistant)
                != (next.enabled, &next.search, &next.assistant)
        });
        if self.settings.as_ref() == Some(&next) {
            return Ok(());
        }
        if let Some(tray) = &self.tray {
            tray.set_menu(client_menu(&next).map_err(|error| error.to_string())?);
        }
        self.settings = Some(next.clone());
        if !refresh_hotkeys {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            && !std::env::var_os("XDG_SESSION_TYPE").is_some_and(|value| value == "x11")
        {
            self.wayland = None;
            if next.enabled {
                self.wayland = Some(
                    super::wayland_shortcuts::WaylandShortcuts::start(
                        _ctx,
                        parse_shortcut(&next.search)?,
                        parse_shortcut(&next.assistant)?,
                    )
                    .map_err(|error| error.to_string())?,
                );
            }
            return Ok(());
        }
        if let Some(manager) = &self.manager {
            for hotkey in self.registered.iter_mut().filter_map(Option::take) {
                let _ = manager.unregister(hotkey);
            }
        }
        if !next.enabled {
            return Ok(());
        }
        let manager = match &self.manager {
            Some(manager) => manager,
            None => {
                self.manager = Some(GlobalHotKeyManager::new().map_err(|error| error.to_string())?);
                self.manager.as_ref().expect("shortcut manager installed")
            }
        };
        let mut errors = Vec::new();
        for (slot, text) in self
            .registered
            .iter_mut()
            .zip([next.search, next.assistant])
        {
            let result = parse_shortcut(&text).and_then(|hotkey| {
                manager.register(hotkey).map_err(|error| match error {
                    global_hotkey::Error::AlreadyRegistered(_) => {
                        ui_text("Shortcut already in use. Choose a different combination.")
                    }
                    _ => error.to_string(),
                })?;
                Ok(hotkey)
            });
            match result {
                Ok(hotkey) => *slot = Some(hotkey),
                Err(error) => errors.push(format!("{text}: {error}")),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(", "))
        }
    }
}

fn client_menu(settings: &LaunchSettings) -> io::Result<Menu> {
    let launch = Submenu::new(ui_text("Launch preferences"), true);
    launch
        .append_items(&[
            &CheckMenuItem::with_id(
                "login",
                ui_text("Open at login"),
                true,
                settings.login,
                None,
            ),
            &CheckMenuItem::with_id(
                "quick",
                ui_text("Enable quick search"),
                true,
                settings.enabled,
                None,
            ),
            &PredefinedMenuItem::separator(),
            &CheckMenuItem::with_id(
                "background",
                ui_text("Keep in background at login"),
                true,
                settings.background,
                None,
            ),
            &CheckMenuItem::with_id(
                "foreground",
                ui_text("Show window at login"),
                true,
                !settings.background,
                None,
            ),
        ])
        .map_err(io::Error::other)?;
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id("workspace", ui_text("Open workspace"), true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id(
            "search",
            format!("{} ({})", ui_text("Command search"), settings.search),
            settings.enabled,
            None,
        ),
        &MenuItem::with_id(
            "assistant",
            format!("{} ({})", ui_text("AI assistant"), settings.assistant),
            settings.enabled,
            None,
        ),
        &MenuItem::with_id("preferences", ui_text("Edit shortcuts"), true, None),
        &launch,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", ui_text("Quit ion-of-notes"), true, None),
    ])
    .map_err(io::Error::other)?;
    Ok(menu)
}

impl IonOfNotesApp {
    /// Register the desktop shell for a real native process.
    pub fn attach_native_launcher(&mut self, ctx: &egui::Context, login_start: bool) {
        if self.screenshot.is_some() {
            return;
        }
        let (launcher, error) = NativeLauncher::new(ctx, &self.settings.device);
        if let Some(error) = error {
            tracing::warn!(%error, "could not initialize the desktop tray");
            self.settings.status = Some(error.to_string());
        }
        if launcher.tray.is_some()
            && login_start
            && self.settings.device.open_at_login
            && self.settings.device.background_at_login
            && !self.first_run_setup
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        self.launcher = Some(launcher);
        if self.ai_chat.open {
            self.refresh_ai_status();
        }
    }

    fn show_main_viewport(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::Minimized(false),
        );
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub(super) fn poll_launcher(&mut self, ctx: &egui::Context) {
        let Some(launcher) = &mut self.launcher else {
            return;
        };
        if let Err(error) = launcher.sync(&self.settings.device, ctx) {
            self.settings.status = Some(format!(
                "{} {error}",
                ui_text("Could not activate desktop shortcuts.")
            ));
        }
        let mut actions = launcher
            .tray
            .as_ref()
            .map(NativeTray::take_events)
            .unwrap_or_default();
        #[cfg(target_os = "linux")]
        if let Some(wayland) = &launcher.wayland {
            for event in wayland.events() {
                match event {
                    Ok(LauncherPanel::Search) => actions.push("search".into()),
                    Ok(LauncherPanel::Assistant) => actions.push("assistant".into()),
                    Err(error) => {
                        self.settings.status = Some(format!(
                            "{} {error}",
                            ui_text("Could not activate desktop shortcuts.")
                        ));
                    }
                }
            }
        }
        for id in launcher.events.try_iter() {
            if launcher.registered[0].is_some_and(|hotkey| hotkey.id == id) {
                actions.push("search".into());
            } else if launcher.registered[1].is_some_and(|hotkey| hotkey.id == id) {
                actions.push("assistant".into());
            }
        }
        for action in actions {
            match action.as_str() {
                ACTIVATE | "assistant" if self.settings.device.quick_search => {
                    self.toggle_launcher(LauncherPanel::Assistant, ctx)
                }
                "search" if self.settings.device.quick_search => {
                    self.toggle_launcher(LauncherPanel::Search, ctx)
                }
                ACTIVATE | "workspace" => {
                    self.close_launcher();
                    self.show_main_viewport(ctx);
                }
                "preferences" => {
                    self.close_launcher();
                    self.show_main_viewport(ctx);
                    self.settings.open = true;
                    self.settings.page = "Preferences".into();
                    self.settings.query = "shortcut".into();
                }
                "login" | "quick" | "background" | "foreground" => {
                    let mut device = self.settings.device.clone();
                    match action.as_str() {
                        "login" => device.open_at_login = !device.open_at_login,
                        "quick" => device.quick_search = !device.quick_search,
                        "background" => device.background_at_login = true,
                        _ => device.background_at_login = false,
                    }
                    self.set_device_preferences(device);
                    if !self.settings.device.quick_search {
                        self.close_launcher();
                    }
                    if let Some(launcher) = self.launcher.as_mut() {
                        launcher.settings = None;
                    }
                }
                "quit" => {
                    self.close_launcher();
                    self.show_main_viewport(ctx);
                    self.request_close(ctx);
                }
                _ => {}
            }
        }
        if self.launcher_panel.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn toggle_launcher(&mut self, panel: LauncherPanel, ctx: &egui::Context) {
        if self.shutdown.is_active() || self.first_run_setup {
            self.show_main_viewport(ctx);
            return;
        }
        if self
            .launcher_panel
            .as_ref()
            .is_some_and(|window| window.panel == panel)
        {
            self.close_launcher();
        } else {
            match panel {
                LauncherPanel::Search => {
                    self.apply_search(SearchCommand::OpenSearch);
                }
                LauncherPanel::Assistant => self.apply_ai(AiCommand::OpenAiChat),
            }
            self.launcher_panel = Some(LauncherWindow::new(panel));
        }
        ctx.request_repaint();
    }

    fn close_launcher(&mut self) {
        match self.launcher_panel.take().map(|window| window.panel) {
            Some(LauncherPanel::Search) => self.search.open = false,
            Some(LauncherPanel::Assistant) => self.ai_chat.open = false,
            None => {}
        }
    }

    pub(super) fn render_launcher(
        &mut self,
        ctx: &egui::Context,
        view: &ViewState,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) -> bool {
        let Some(window) = &self.launcher_panel else {
            return false;
        };
        let panel = window.panel;
        if !self.settings.device.quick_search
            || match panel {
                LauncherPanel::Search => !self.search.open,
                LauncherPanel::Assistant => !self.ai_chat.open,
            }
        {
            self.close_launcher();
            return false;
        }
        let updates: Vec<_> = window.receive.try_iter().collect();
        for input in updates {
            if input.close {
                self.close_launcher();
                return true;
            }
            if let Some(draft) = input.draft {
                self.ai_chat.draft = draft;
            }
            if input.consumed_focus {
                self.ai_chat.focus_input = false;
            }
            let navigate = input.commands.iter().any(|command| {
                matches!(
                    command,
                    Command::SelectPage(_)
                        | Command::ActivateNewTab(_)
                        | Command::ActivateSelectedNewTab
                        | Command::Ai(AiCommand::OpenAiSettings | AiCommand::ResolveAction(true))
                )
            });
            let save_directly = !self
                .ai_approval_mode()
                .requires_approval(super::AiActionKind::Write)
                && input
                    .commands
                    .iter()
                    .any(|command| matches!(command, Command::Ai(AiCommand::ProposeAnswerPage)));
            if navigate || save_directly {
                self.show_main_viewport(ctx);
            }
            commands.extend(input.commands);
        }
        let Some(window) = &self.launcher_panel else {
            return true;
        };
        let title = match panel {
            LauncherPanel::Search => ui_text("Command search"),
            LauncherPanel::Assistant => ui_text("Workspace assistant"),
        };
        let builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([780.0, 640.0])
            .with_min_inner_size([620.0, 460.0])
            .with_active(true)
            .with_always_on_top();
        let content = match panel {
            LauncherPanel::Search => LauncherContent::Search {
                workspace: self.workspace.clone(),
                view: Box::new(view.clone()),
            },
            LauncherPanel::Assistant => LauncherContent::Assistant {
                chat: Mutex::new(self.ai_chat.clone()),
                status: AssistantStatus::from(&self.ai),
                mode: self.ai_approval_mode(),
                enter_new_line: self.settings.device.enter_new_line,
            },
        };
        let send = window.send.clone();
        let palette = *palette;
        ctx.show_viewport_deferred(window.id, builder, move |ui, _| {
            let input = content.render(ui, &palette);
            if (input.close
                || input.consumed_focus
                || input.draft.is_some()
                || !input.commands.is_empty())
                && send.send(input).is_ok()
            {
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
        });
        true
    }
}
