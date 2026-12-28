//! Commands owned by ai.

#[derive(Debug, Clone)]
pub(in crate::ui) enum AiCommand {
    OpenAiChat,
    CloseAiChat,
    OpenAiSettings,
    AskAi(String),
    SetApprovalMode(crate::ui::AiApprovalMode),
    ProposeAnswerPage,
    ResolveAction(bool),
    SetAiEndpoint(String),
    SetAiProvider(crate::ai_provider::AiProvider),
    SetAiModel(String),
    ToggleAiCli,
    RefreshAiStatus,
}
