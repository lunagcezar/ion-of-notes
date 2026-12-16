//! Commands owned by ai.

#[derive(Debug, Clone)]
pub(in crate::ui) enum AiCommand {
    OpenAiChat,
    AskAi(String),
    SetAiEndpoint(String),
    SetAiProvider(crate::ai_provider::AiProvider),
    SetAiModel(String),
    ToggleAiCli,
    RefreshAiStatus,
}
