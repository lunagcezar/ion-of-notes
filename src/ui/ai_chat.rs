//! Shared assistant conversation and workspace action review.

use egui::{Align2, Vec2};
use serde::{Deserialize, Serialize};

use super::app::AiState;
use super::commands::{AiCommand, Command};
use super::composer::{composer_return_key, submit_pressed};
use super::palette::Palette;
use crate::i18n::ui_text;
use crate::model::Page;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiApprovalMode {
    AlwaysAsk,
    #[default]
    Review,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiActionKind {
    Read,
    Write,
    Sensitive,
}

impl AiApprovalMode {
    pub fn requires_approval(self, kind: AiActionKind) -> bool {
        match self {
            Self::AlwaysAsk => kind != AiActionKind::Read,
            Self::Review => kind == AiActionKind::Sensitive,
            Self::Skip => false,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::AlwaysAsk => "Always ask",
            Self::Review => "Review for me",
            Self::Skip => "Skip approvals",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::AlwaysAsk => "Ask before making workspace changes.",
            Self::Review => "Ask before sensitive actions.",
            Self::Skip => "Run available actions without a confirmation.",
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct AiChat {
    pub open: bool,
    pub focus_input: bool,
    pub draft: String,
    pub last_prompt: String,
    pub pending: Option<Page>,
    pub transient_mode: AiApprovalMode,
    pub history: Vec<(String, String)>,
}

impl AiChat {
    pub(super) fn next_prompt(&mut self, prompt: String, answer: Option<&str>) -> String {
        if let Some(answer) = answer
            && !self.last_prompt.is_empty()
        {
            if self.history.len() == 8 {
                self.history.remove(0);
            }
            self.history
                .push((std::mem::take(&mut self.last_prompt), answer.to_owned()));
        }
        self.last_prompt.clone_from(&prompt);
        if self.history.is_empty() {
            return prompt;
        }
        use std::fmt::Write as _;
        let mut conversation =
            String::from("Continue this conversation. Answer the final user message.\n");
        for (user, assistant) in &self.history {
            let user: String = user.chars().take(2_000).collect();
            let assistant: String = assistant.chars().take(2_000).collect();
            let _ = writeln!(conversation, "\nUser: {user}\nAssistant: {assistant}");
        }
        let _ = writeln!(conversation, "\nUser: {prompt}\nAssistant:");
        conversation
    }
}

pub(super) struct AssistantStatus {
    answer: Option<String>,
    error: Option<String>,
    busy: bool,
    checking: bool,
    ready: bool,
}

impl From<&AiState> for AssistantStatus {
    fn from(ai: &AiState) -> Self {
        Self {
            answer: ai.answer.clone(),
            error: ai.error.clone(),
            busy: ai.events.is_some(),
            checking: ai.checking,
            ready: ai.can_test(),
        }
    }
}

pub(super) fn render_assistant(
    ctx: &egui::Context,
    chat: &mut AiChat,
    ai: &AssistantStatus,
    mode: AiApprovalMode,
    enter_new_line: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let size = ctx.viewport_rect().size();
    let detached = ctx.viewport_id() != egui::ViewportId::ROOT;
    let mut open = true;
    let window = egui::Window::new(ui_text("Workspace assistant"))
        .id(egui::Id::unique("workspace_assistant"))
        .open(&mut open)
        .title_bar(!detached)
        .collapsible(false)
        .resizable(false);
    let window = if detached {
        window
            .fixed_pos(ctx.viewport_rect().min)
            .fixed_size((size - Vec2::splat(24.0)).max(Vec2::ZERO))
            .frame(egui::Frame::NONE.fill(palette.content).inner_margin(12))
    } else {
        window
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(
                (size.x - 48.0).min(620.0),
                (size.y - 100.0).min(470.0),
            ))
    };
    window.show(ctx, |ui| {
        let mut send = false;
        let message_space = (ui.available_height() - 115.0).max(110.0);
        super::autoscroll::ScrollArea::vertical()
            .max_height(message_space)
            .show(ui, |ui| {
                ui.set_min_height(message_space);
                for (prompt, answer) in &chat.history {
                    ui.strong(prompt);
                    ui.label(answer);
                    ui.add_space(8.0);
                }
                if !chat.last_prompt.is_empty() {
                    ui.strong(&chat.last_prompt);
                }
                if let Some(answer) = &ai.answer {
                    ui.label(answer);
                } else if ai.busy {
                    ui.spinner();
                    ui.label(ui_text("Generating an answer…"));
                } else if let Some(error) = &ai.error {
                    ui.colored_label(palette.danger, error);
                } else if chat.last_prompt.is_empty() {
                    ui.heading(ui_text("What would you like to work on?"));
                    for (label, prompt) in [
                        ("Draft a meeting agenda", "Help me draft a meeting agenda."),
                        ("Outline a project", "Help me outline a new project."),
                        ("Plan my week", "Help me make a plan for the upcoming week."),
                    ] {
                        if ui.button(ui_text(label)).clicked() {
                            chat.draft = ui_text(prompt);
                        }
                    }
                }
            });
        if let Some(page) = &chat.pending {
            ui.separator();
            ui.label(format!("{} {}", ui_text("Create page"), page.title));
            ui.horizontal(|ui| {
                if ui.button(ui_text("Approve")).clicked() {
                    commands.push(Command::Ai(AiCommand::ResolveAction(true)));
                }
                if ui.button(ui_text("Decline")).clicked() {
                    commands.push(Command::Ai(AiCommand::ResolveAction(false)));
                }
            });
        }
        let edit = ui.add(
            egui::TextEdit::multiline(&mut chat.draft)
                .desired_width(f32::INFINITY)
                .desired_rows(2)
                .return_key(composer_return_key(enter_new_line))
                .hint_text(ui_text("Ask the workspace assistant")),
        );
        if std::mem::take(&mut chat.focus_input) {
            edit.request_focus();
        }
        let ready = ai.ready && chat.pending.is_none();
        send |= submit_pressed(&edit, enter_new_line);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!ai.busy && chat.pending.is_none(), |ui| {
                super::widgets::select_popup(ui, &ui_text(mode.label()), None, palette, |ui| {
                    for choice in [
                        AiApprovalMode::AlwaysAsk,
                        AiApprovalMode::Review,
                        AiApprovalMode::Skip,
                    ] {
                        if super::widgets::select_option(
                            ui,
                            &ui_text(choice.label()),
                            mode == choice,
                            palette,
                        ) {
                            commands.push(Command::Ai(AiCommand::SetApprovalMode(choice)));
                        }
                        ui.weak(ui_text(choice.description()));
                    }
                });
            });
            send |= ui
                .add_enabled(
                    ready && !chat.draft.trim().is_empty(),
                    egui::Button::new(ui_text("Send")),
                )
                .clicked();
            if ai.answer.is_some()
                && chat.pending.is_none()
                && ui.button(ui_text("Save answer as page")).clicked()
            {
                commands.push(Command::Ai(AiCommand::ProposeAnswerPage));
            }
            if !ai.ready && !ai.busy && !ai.checking && ui.button(ui_text("AI settings")).clicked()
            {
                commands.push(Command::Ai(AiCommand::OpenAiSettings));
            }
        });
        if send && ready && !chat.draft.trim().is_empty() {
            let prompt = std::mem::take(&mut chat.draft);
            commands.push(Command::Ai(AiCommand::AskAi(prompt)));
        }
    });
    if !open
        || (!egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
    {
        commands.push(Command::Ai(AiCommand::CloseAiChat));
    }
}
