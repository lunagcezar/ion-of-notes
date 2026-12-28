//! Command family: ai.

use crate::ai_provider::{AiProbe, AiProgress};
use crate::model::{Block, BlockKind, Page};
use crate::ui::workspace_operation::WorkspaceOperation;
use crate::ui::{AiActionKind, AiApprovalMode};
use std::sync::Arc;

use super::super::app::{AiEvent, IonOfNotesApp};
use super::super::commands::AiCommand;
impl IonOfNotesApp {
    pub(in crate::ui) fn refresh_ai_status(&mut self) {
        self.ai.status = AiProbe::default();
        self.ai.status_slot = Default::default();
        self.ai.checking = true;
        let provider = self.ai.provider;
        let config = self.ai.config.clone();
        let slot = Arc::clone(&self.ai.status_slot);
        std::thread::spawn(move || {
            let status = provider.probe(&config);
            if let Ok(mut result) = slot.lock() {
                *result = Some(status);
            }
        });
    }

    pub(in crate::ui) fn ai_approval_mode(&self) -> AiApprovalMode {
        self.navigation_key()
            .and_then(|key| self.settings.device.ai_approvals.get(&key))
            .copied()
            .unwrap_or(self.ai_chat.transient_mode)
    }

    fn save_answer_page(&mut self, page: Page) {
        self.begin_workspace_operation(WorkspaceOperation::Import(vec![page]));
    }

    pub(in crate::ui) fn apply_ai(&mut self, command: AiCommand) {
        match command {
            // ---- AI assistant ------------------------------------------
            AiCommand::OpenAiChat => {
                self.close_overlays();
                self.ai_chat.open = true;
                self.ai_chat.focus_input = true;
                if self.ai.status.models.is_empty() && !self.ai.checking {
                    self.refresh_ai_status();
                }
            }
            AiCommand::CloseAiChat => self.ai_chat.open = false,
            AiCommand::OpenAiSettings => {
                self.close_overlays();
                self.settings.open = true;
                self.settings.page = "AI assistant".to_string();
            }
            AiCommand::SetApprovalMode(mode) => {
                if self.ai.events.is_none() && self.ai_chat.pending.is_none() {
                    if let Some(key) = self.navigation_key() {
                        self.settings.device.ai_approvals.insert(key, mode);
                        if self.screenshot.is_none()
                            && let Err(error) = self.settings.device.save()
                        {
                            self.ai.error = Some(error.to_string());
                        }
                    } else {
                        self.ai_chat.transient_mode = mode;
                    }
                }
            }
            AiCommand::ProposeAnswerPage => {
                if let Some(answer) = self.ai.answer.as_ref()
                    && self.ai_chat.pending.is_none()
                    && !answer.trim().is_empty()
                    && !self.shutdown.is_active()
                {
                    let mut page = Page::new(
                        uuid::Uuid::new_v4().to_string(),
                        crate::i18n::ui_text("Assistant draft"),
                        "",
                    );
                    page.blocks = answer
                        .lines()
                        .map(|line| {
                            Block::new(uuid::Uuid::new_v4().to_string(), BlockKind::Paragraph, line)
                        })
                        .collect();
                    if self
                        .ai_approval_mode()
                        .requires_approval(AiActionKind::Write)
                    {
                        self.ai_chat.pending = Some(page);
                    } else {
                        self.save_answer_page(page);
                    }
                }
            }
            AiCommand::ResolveAction(approved) => {
                if let Some(page) = self.ai_chat.pending.take()
                    && approved
                    && !self.shutdown.is_active()
                {
                    self.save_answer_page(page);
                }
            }
            AiCommand::AskAi(prompt) => {
                if self.ai.can_test() {
                    let prompt = if self.ai_chat.open {
                        self.ai_chat.next_prompt(prompt, self.ai.answer.as_deref())
                    } else {
                        self.ai_chat.last_prompt.clear();
                        prompt
                    };
                    let config = self.ai.config.clone();
                    let provider = self.ai.provider;
                    let (sender, events) = std::sync::mpsc::channel();
                    self.ai.clear_result();
                    self.ai.events = Some(events);
                    self.ai.progress = Some(AiProgress::Preparing);
                    std::thread::spawn(move || {
                        let result = provider.generate_with_progress(&config, &prompt, |phase| {
                            let _ = sender.send(AiEvent::Progress(phase));
                        });
                        let _ = sender.send(AiEvent::Complete(result));
                    });
                }
            }
            AiCommand::SetAiProvider(provider) => {
                if self.ai.provider != provider {
                    let config = self
                        .ai
                        .other_configs
                        .remove(&provider)
                        .unwrap_or_else(|| provider.default_config());
                    let previous = std::mem::replace(&mut self.ai.config, config);
                    self.ai.other_configs.insert(self.ai.provider, previous);
                    self.ai.provider = provider;
                    self.ai.clear_result();
                    self.refresh_ai_status();
                }
            }
            AiCommand::SetAiEndpoint(endpoint) => {
                self.ai.config.endpoint = endpoint;
                self.ai.clear_result();
                self.ai.status = AiProbe::default();
                self.ai.status_slot = Default::default();
                self.ai.checking = false;
            }
            AiCommand::SetAiModel(model) => {
                if self.ai.status.can_generate(&model) && self.ai.config.model != model {
                    self.ai.config.model = model;
                    self.ai.clear_result();
                }
            }
            AiCommand::ToggleAiCli => {
                self.ai.config.prefer_cli = !self.ai.config.prefer_cli;
                self.ai.clear_result();
                self.refresh_ai_status();
            }
            AiCommand::RefreshAiStatus => self.refresh_ai_status(),
        }
    }
}
