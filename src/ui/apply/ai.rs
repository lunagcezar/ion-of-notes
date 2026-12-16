//! Command family: ai.

use crate::ai_provider::{AiProbe, AiProgress};
use std::sync::Arc;

use super::super::app::{AiEvent, NotionApp};
use super::super::commands::Command;
impl NotionApp {
    fn refresh_ai_status(&mut self) {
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

    pub(super) fn apply_ai(&mut self, command: Command, _commands: &mut Vec<Command>) {
        match command {
            // ---- AI assistant ------------------------------------------
            Command::OpenAiChat => {
                self.close_overlays();
                self.settings.open = true;
                self.settings.page = "AI assistant".to_string();
                self.ai.answer = None;
                self.ai.error = None;
            }
            Command::SetAiQuery(query) => self.ai.query = query,
            Command::AskAi(prompt) => {
                if self.ai.can_test() {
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
            Command::ClearAi => {
                self.ai.query.clear();
                self.ai.clear_result();
            }
            Command::SetAiProvider(provider) => {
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
            Command::SetAiEndpoint(endpoint) => {
                self.ai.config.endpoint = endpoint;
                self.ai.clear_result();
                self.ai.status = AiProbe::default();
                self.ai.status_slot = Default::default();
                self.ai.checking = false;
            }
            Command::SetAiModel(model) => {
                if self.ai.status.can_generate(&model) && self.ai.config.model != model {
                    self.ai.config.model = model;
                    self.ai.clear_result();
                }
            }
            Command::ToggleAiCli => {
                self.ai.config.prefer_cli = !self.ai.config.prefer_cli;
                self.ai.clear_result();
                self.refresh_ai_status();
            }
            Command::RefreshAiStatus => self.refresh_ai_status(),
            other => debug_assert!(false, "unexpected ai command: {other:?}"),
        }
    }
}
