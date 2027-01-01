//! Command shapes and the small pure builders shared by the UI.
//!
//! Every user-visible state change is collected as a `Command` and applied
//! through the `Client`; the render modules never mutate server state directly.
//! Keeping the shapes here separates "what can happen" from the state machine
//! in `ui::app` (SRP, spec-017).

use crate::collab::{Access, Role};
use crate::model::{BlockKind, PropertyType, PropertyValue, ViewType, Workspace};
use egui::Pos2;

use super::block_selection::BlockFormat;

/// Tabs of the page-icon picker (spec-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum IconTab {
    Emoji,
    Icons,
    Upload,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DatabaseDisplay {
    #[default]
    Table,
    Board,
    Calendar,
}
/// One floating panel of the block selection toolbar (spec-158).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BlockToolbarPanel {
    Type,
    Color,
    Link,
    Comment,
    React,
    More,
}

/// The popover opened from the customize-sidebar rows (spec-062).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum SidebarMenu {
    Shortcut,
    Section,
    Tab(String),
    RenameTab(String),
    AddTab,
    RowSettings {
        section: String,
        shortcut: Option<String>,
    },
}

/// Create or rename dialog for the workspace catalog (spec-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkspaceDialogMode {
    Create,
    Rename,
}

/// How Library opens a page when a row is selected (spec-166).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PeekMode {
    #[default]
    Side,
    Center,
    FullPage,
    NewTab,
}

impl PeekMode {
    pub fn label(self) -> &'static str {
        match self {
            PeekMode::Side => "Side peek",
            PeekMode::Center => "Center peek",
            PeekMode::FullPage => "Full page",
            PeekMode::NewTab => "New tab",
        }
    }
}

/// One entry in the "Open in new tab…" switcher opened by the tab-strip `+`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NewTabChoice {
    NewPage,
    Page(String),
}

/// Pure builder for the switcher rows (DRY: used by the dialog and by the
/// keyboard activation path). `New page` always leads the list.
pub(super) fn new_tab_choices(ws: &Workspace, query: &str) -> Vec<NewTabChoice> {
    let q = query.trim().to_lowercase();
    let mut choices = vec![NewTabChoice::NewPage];
    for page in &ws.pages {
        if q.is_empty()
            || page.title.to_lowercase().contains(&q)
            || page.plain_text().to_lowercase().contains(&q)
        {
            choices.push(NewTabChoice::Page(page.id.clone()));
        }
    }
    choices
}

/// Decide whether a frame can mutate the workspace and therefore needs a
/// pre-frame undo snapshot. Idle and popup-only frames skip the clone
/// (spec-101). `text_input_active` means a real text/key event arrived this
/// frame, not merely that a field keeps keyboard focus.
pub fn frame_may_mutate(
    commands_empty: bool,
    pointer_active: bool,
    text_input_active: bool,
    popup_open: bool,
) -> bool {
    !commands_empty || pointer_active || (!popup_open && text_input_active)
}

mod ai;
pub(super) use ai::AiCommand;
mod search;
pub(super) use search::SearchCommand;
mod server;
pub(super) use server::ServerCommand;

/// The command family that owns the transition. `apply_commands` uses this
/// classification to route one command to one `ui::apply/*` module, so the
/// state machine is not one giant switch (spec-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommandFamily {
    Navigation,
    Library,
    Sharing,
    Blocks,
    Workspace,
    Tabs,
    Ai,
    Search,
    Settings,
    E2ee,
    PageActions,
    Crdt,
    Server,
    NoOp,
}

/// Sidebar navigation, favorites and layout commands (spec-098).
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) enum SidebarCmd {
    Toggle,
    ToggleExpand(String),
    ToggleFavorite(String),
    ToggleSectionHidden(String),
    ToggleShortcutHidden(String, String),
    MoveSection(String, usize),
    MoveToTab(String, Option<String>, Option<String>),
    SectionLimit(String, Option<usize>),
    ShortcutOpen(String, String, crate::model::ShortcutOpen),
    ShortcutPanel(String, String, Option<String>),
    MoveShortcut(String, String, String, Option<usize>),
    SetShowExcluded(bool),
    ToggleNav(String),
    AddTab,
    AddPreset(String),
    RestoreHomeTab,
    ResetPresetTab(String),
    RenameTab(String, String, Option<String>),
    EditPreset(Option<String>),
    DuplicatePreset,
    DiscardPreset,
    SavePreset,
    DeletePreset(String),
    PresetName(String),
    PresetIcon(Option<String>),
    PresetDefault(bool),
    PublishedPresetDefault(String, bool),
    SwitchTab(String),
    RemoveTab(String),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum InitialWorkspaceChoice {
    Local,
    Anonymous,
    SelfHosted,
}

/// The active panel of the first-run and signed-out sign-in popup flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SignInStep {
    #[default]
    Choice,
    Server,
    Credentials,
}

/// Every user-visible state change is collected as a `Command` and applied
/// through the `Client`, so the UI never mutates server state directly.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) enum Command {
    SelectPage(String),
    NewPage(Option<String>),
    BeginChildPage(String),
    ConfirmSidebarChild(String),
    CancelSidebarChild,
    DeletePage(String),
    RestorePage(String),
    OpenSettings,
    CloseSettings,
    ToggleTheme,
    Sidebar(SidebarCmd),
    SetDatabaseDisplay(DatabaseDisplay),
    OpenLibrary,
    CloseLibrary,
    SetLibraryTab(String),
    OpenPeek(String),
    OpenShortcutPeek(String, PeekMode),
    ClosePeek,
    SetPeekMode(PeekMode),
    MovePage {
        id: String,
        parent: Option<String>,
    },
    BeginRenamePage(String),
    SetPageRenameInput(String),
    CommitPageRename,
    CancelPageRename,
    OpenShare,
    People(super::people::PeopleAction),
    CloseShare,
    SetInviteInput(String),
    SetInviteRole(Role),
    SetInviteMessage(String),
    SendInvites,
    SetGeneralAccess(Access),
    SetWorkspaceCreateE2ee(bool),
    OpenE2eeSettings,
    OpenE2eeWorkspaceCreate,
    SetE2eeUnlockInput(String),
    UnlockE2ee,
    UnlockE2eeWithDevice,
    UseE2eeRecoveryKey,
    LockE2ee,
    EnableE2eeWorkspace,
    DismissE2eeRecoveryKey,
    CopyE2eeRecoveryKey,
    RefreshE2eeDevices,
    CopyPairingRequest,
    SetPairingRequest(String),
    ApprovePairing,
    StartE2eeVerification(String),
    AckE2eeVerification(String),
    ConfirmE2eeVerification(String),
    SelectE2eeRevocation(Option<String>),
    ConfirmE2eeRevocation(String),
    OpenInbox,
    CloseInbox,
    GoBack,
    GoForward,
    GoUpLevel,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    ToggleFullscreen,
    OpenSlash {
        block: String,
        pos: Pos2,
        query: String,
        actions: bool,
    },
    CloseSlash,
    ClearSlashDismissed,
    SetBlockKind(String, BlockKind),
    SetBlockColor {
        block: String,
        color: String,
        background: bool,
    },
    DropImageFiles(super::image_drop::ImageDropTarget, Vec<std::path::PathBuf>),
    RelocateImage {
        page: String,
        block: String,
        destination: Option<String>,
    },
    InsertImageBlocks(
        super::image_drop::ImageDropTarget,
        Vec<crate::model::ImageBlock>,
    ),
    ResizeImageBlock {
        page: String,
        block: String,
        width_percent: u8,
    },
    OpenImageViewer {
        page: String,
        block: String,
        crop: bool,
    },
    CloseImageViewer,
    // Desktop video viewer (spec-352).
    OpenVideoViewer,
    CloseVideoViewer,
    UploadPageVideo,
    PlayPageVideo(String),
    SetImageCrop {
        page: String,
        block: String,
        crop: Option<crate::model::ImageCrop>,
    },
    DownloadImageBlock {
        page: String,
        block: String,
    },
    ApplyMarkdown {
        block: String,
        kind: BlockKind,
        prefix: String,
    },
    InsertBlockAfter(String),
    AppendBlock,
    /// Insert a block above (`above`) or below the given block, then open the
    /// block menu for the new block. Alt+click adds above (spec-013).
    AddBlock {
        block: String,
        above: bool,
        pos: Pos2,
    },
    /// Drag-to-reorder state for the six-dot block handle.
    StartBlockDrag(String),
    HoverBlockDrag {
        block: String,
        before: bool,
    },
    DropBlock,
    CancelBlockDrag,
    SplitBlock(String),
    ClearBlockFocus,
    /// Delete an empty block and place the caret at the end of the previous
    /// block (spec-163).
    BackspaceEmptyBlock(String),
    /// Page-level text selection across blocks (Ctrl+A, Ctrl+C, drag).
    SelectAllBlocks,
    CopyBlockSelection,
    DragBlockSelection(super::block_selection::BlockTextSelection),
    ClearBlockSelection,
    /// Selection toolbar actions that apply to every selected block.
    SetSelectedBlocksKind(BlockKind),

    DuplicateBlockSelection,
    DuplicateBlock(String),
    DeleteBlockSelection,
    ToggleBlockToolbarPanel(BlockToolbarPanel),
    CloseBlockToolbarPanel,
    /// Inline text selection formatting and copying (spec-157/158).
    ToggleBlockTextFormat {
        block: String,
        start: usize,
        end: usize,
        format: BlockFormat,
    },
    SetBlockTextColor {
        block: String,
        start: usize,
        end: usize,
        color: String,
    },
    SetSelectedBlocksTextColor(String),
    ClearSelectedBlocksFormatting,
    ClearBlockTextFormatting {
        block: String,
        start: usize,
        end: usize,
    },
    SetBlockTextLink {
        block: String,
        start: usize,
        end: usize,
        url: String,
    },
    SetSelectedBlocksLink(String),
    MarkBlockTextEquation {
        block: String,
        start: usize,
        end: usize,
    },
    ToggleBlockReaction {
        block: String,
        start: usize,
        end: usize,
        emoji: String,
    },
    ToggleSelectedBlocksReaction(String),
    CopyBlockText {
        block: String,
        start: usize,
        end: usize,
    },
    SetInlineLinkInput(String),
    SetInlineSelection {
        block: String,
        start: usize,
        end: usize,
    },
    ClearInlineSelection,
    SetInlineCommentAttachment(String),
    SetInlineCommentStatus(String),
    ToggleInlineCommentMentions,
    MentionInlineComment(String),
    DeleteBlock(String),
    ToggleTodo(String),
    CycleStatus(String),
    AddRow,
    SetDatabaseCell {
        row_id: String,
        property_id: String,
        value: PropertyValue,
    },
    AddDatabaseRow {
        data_source_id: String,
    },
    DeleteDatabaseRow {
        data_source_id: String,
        row_id: String,
    },
    AddDatabaseProperty {
        data_source_id: String,
        name: String,
        kind: PropertyType,
    },
    RenameDatabaseProperty {
        data_source_id: String,
        property_id: String,
        name: String,
    },
    DeleteDatabaseProperty {
        data_source_id: String,
        property_id: String,
    },
    AddDatabaseOption {
        data_source_id: String,
        property_id: String,
        name: String,
    },
    AddRelationProperty {
        data_source_id: String,
        name: String,
        target_data_source_id: String,
        single_property: bool,
    },
    SetFormulaExpression {
        data_source_id: String,
        property_id: String,
        expression: String,
    },
    SetRollupConfig {
        data_source_id: String,
        property_id: String,
        relation_property_id: String,
        rollup_property_id: String,
        function: String,
    },
    CreateDatabaseView {
        data_source_id: String,
        kind: ViewType,
    },
    ResetWorkspace,
    ToggleWorkspaceConflictCompare,
    ResolveWorkspaceConflict(crate::model::ConflictResolution),
    RequestRemoteWorkspaceConflict,
    ConfirmRemoteWorkspaceConflict,
    CancelRemoteWorkspaceConflict,
    // Tabs and the "+" switcher.
    OpenNewTab,
    CloseNewTab,
    SetNewTabQuery(String),
    SetNewTabSelected(usize),
    MoveNewTabSelection(i32),
    ActivateNewTab(NewTabChoice),
    ActivateSelectedNewTab,
    SelectTab(usize),
    CloseTab(usize),
    PreviousTab,
    NextTab,
    ReopenClosedTab,
    // Onboarding and templates (spec-027).
    OpenOnboarding,
    ChooseInitialWorkspace(InitialWorkspaceChoice),
    CloseOnboarding,
    CompleteOnboarding(String),
    OpenTemplates,
    CloseTemplates,
    ApplyTemplate(String),
    SaveCurrentPageAsTemplate,
    ApplyCustomTemplate(String),
    DeleteCustomTemplate(String),
    // Settings, help and window zoom.
    SetSettingsPage(String),
    SetSettingsQuery(String),
    SetSettingsStatus(String),
    ExportWorkspace,
    CreateLandingPage,
    PickWorkspaceIcon {
        dialog: bool,
    },
    ImportWorkspace(super::imports::ImportSource),
    ExportMembers,
    Account(super::account::AccountAction),
    PickAccountAvatar,
    SetAccountName(String),
    ConfirmAccountDeletion(bool),
    SetAccountConfirmation(String),
    SetDevicePreferences(super::device_preferences::DevicePreferences),
    Dictionary(super::spellcheck::DictionaryAction),
    PreviewNotification,
    DismissNotification,
    OpenShortcuts,
    CloseShortcuts,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    // Editing history and misc.
    Undo,
    Redo,
    DuplicatePage,
    DuplicateSidebarPage(String),
    Reload,
    CopyLink,
    CopyPageLink(String),
    CopyPageName,
    CloseAll,
    // Page icon customization (spec-013).
    OpenIconPicker,
    CloseIconPicker,
    SetIconTab(IconTab),
    SetIconQuery(String),
    SetIconCategory(super::emoji_categories::EmojiCategory),
    PushRecentEmoji(String),
    OpenCustomEmoji,
    CloseCustomEmoji,
    SetCustomEmojiName(String),
    SetCustomEmojiSource(String),
    PickCustomEmojiFile,
    PasteCustomEmoji,
    SaveCustomEmoji,
    SetUploadSource(String),
    PickPageIconFile,
    PastePageIcon,
    UploadPageIcon,
    OpenDiscussion(String),
    CloseDiscussion,
    OpenBlockComments(String),
    OpenBlockCommentsAt(String, String),
    CloseBlockComments,
    OpenPageComment,
    ClosePageComment,
    PageCover(super::cover::CoverAction),
    PickCommentAttachment,
    ToggleCommentResolved(String),
    ToggleCommentRead(String),
    ToggleCommentMuted(String),
    CopyCommentLink(String),
    ToggleCommentReaction {
        id: String,
        emoji: String,
    },
    BeginEditComment(String),
    SetEditCommentInput(String),
    SaveCommentEdit,
    CancelCommentEdit,
    SetPageIcon(String),
    // Page actions / settings from the "..." menu (spec-013).
    OpenPageActions,
    ClosePageActions,
    CopyPageContents,
    TogglePageToc,
    TogglePageDiscussions,
    TogglePageInlineComments,
    TogglePageArchive,
    SetCommentInput(String),
    BeginReply(String),
    CancelReply,
    HoverComment(Option<String>),
    AddPageComment,
    DeletePageComment(String),
    DeleteInlineComment(String),
    SetInlineCommentBlock(Option<String>),
    SetInlineCommentInput(String),
    AddInlineComment,
    SetPageStatus(String),
    // Version history (spec-015).
    OpenVersionHistory,
    CloseVersionHistory,
    SetVersionSelected(usize),
    RestoreVersion(usize),
    ToggleWorkspaceMenu,
    CloseWorkspaceMenu,
    SetSidebarCustomize(bool),
    OpenSidebarMenu(SidebarMenu),
    CloseSidebarMenu,
    AddSidebarShortcut(String, String),
    AddSidebarPageShortcut,
    AddSidebarSection(String, crate::model::SidebarSectionSource),
    RemoveSidebarSection(String),
    RemoveSidebarShortcut(String, String),
    RenameSidebarSection(String, String),
    RenameSidebarShortcut(String, String, String),
    OpenWorkspaceCreate,
    OpenWorkspaceRename,
    CloseWorkspaceDialog,
    SetWorkspaceName(String),
    SetWorkspaceIcon(String),
    ConfirmWorkspaceDialog,
    SwitchWorkspace(String),
    DeleteWorkspace(String, String),
    OpenAppMenu,
    CloseAppMenu,
    ToggleComposeMenu,
    CloseComposeMenu,
    ToggleGridMenu,
    CloseGridMenu,
    ToggleFullWidth,
    ToggleSmallText,
    SetFontStyle(crate::model::PageFont),
    ToggleAvailableOffline,
    TogglePageOffline(String),
    ToggleLockPage,
    // Search / new-tab window panes (spec-013).
    ToggleHighlightPane,
    ToggleFilters,
    // Real-time CRDT and awareness.
    CrdtTextChanged {
        page_id: String,
        block_id: String,
        text: String,
    },
    CrdtCursor {
        page_id: String,
        block_id: String,
        index: usize,
        selection_end: Option<usize>,
    },
    Ai(AiCommand),
    Search(SearchCommand),
    Server(ServerCommand),
    NoOp,
}

impl Command {
    /// A pending edit must be written before this command changes the page or
    /// the workspace structure. One list, consumed by `apply_commands`.
    pub(super) fn forces_flush(&self) -> bool {
        matches!(
            self,
            Command::SelectPage(_)
                | Command::SelectTab(_)
                | Command::CloseTab(_)
                | Command::GoBack
                | Command::GoForward
                | Command::OpenLibrary
                | Command::OpenSettings
                | Command::Reload
                | Command::ConfirmSidebarChild(_)
                | Command::NewPage(_)
                | Command::AddSidebarPageShortcut
                | Command::DeletePage(_)
                | Command::RestorePage(_)
                | Command::DuplicatePage
                | Command::DuplicateSidebarPage(_)
                | Command::ConfirmWorkspaceDialog
                | Command::EnableE2eeWorkspace
                | Command::SwitchWorkspace(_)
                | Command::DeleteWorkspace(..)
                | Command::ResetWorkspace
                | Command::ActivateNewTab(_)
                | Command::OpenNewTab
                | Command::ActivateSelectedNewTab
                | Command::OpenVersionHistory
                | Command::RestoreVersion(_)
                | Command::CloseAll
        )
    }

    /// True when the command changes the document and therefore deserves an
    /// undo entry even inside the typing debounce window (spec-158).
    pub(super) fn forces_undo_snapshot(&self) -> bool {
        matches!(
            self,
            Command::DeleteBlock(_)
                | Command::DeleteBlockSelection
                | Command::DuplicateBlockSelection
                | Command::DuplicateBlock(_)
                | Command::SetBlockKind(_, _)
                | Command::SetBlockColor { .. }
                | Command::InsertImageBlocks(..)
                | Command::RelocateImage { .. }
                | Command::ResizeImageBlock { .. }
                | Command::SetImageCrop { .. }
                | Command::SetSelectedBlocksKind(_)
                | Command::ToggleBlockTextFormat { .. }
                | Command::SetBlockTextColor { .. }
                | Command::SetSelectedBlocksTextColor(_)
                | Command::ClearSelectedBlocksFormatting
                | Command::ClearBlockTextFormatting { .. }
                | Command::SetBlockTextLink { .. }
                | Command::SetSelectedBlocksLink(_)
                | Command::MarkBlockTextEquation { .. }
                | Command::ToggleBlockReaction { .. }
                | Command::ToggleSelectedBlocksReaction(_)
                | Command::ApplyMarkdown { .. }
                | Command::InsertBlockAfter(_)
                | Command::AppendBlock
                | Command::AddBlock { .. }
                | Command::SplitBlock(_)
                | Command::BackspaceEmptyBlock(_)
                | Command::DropBlock
                | Command::ToggleTodo(_)
                | Command::CycleStatus(_)
                | Command::AddRow
                | Command::SetDatabaseCell { .. }
                | Command::AddDatabaseRow { .. }
                | Command::DeleteDatabaseRow { .. }
                | Command::AddDatabaseProperty { .. }
                | Command::RenameDatabaseProperty { .. }
                | Command::DeleteDatabaseProperty { .. }
                | Command::AddDatabaseOption { .. }
                | Command::AddRelationProperty { .. }
                | Command::SetFormulaExpression { .. }
                | Command::SetRollupConfig { .. }
                | Command::CreateDatabaseView { .. }
                | Command::DeletePage(_)
                | Command::MovePage { .. }
                | Command::ConfirmSidebarChild(_)
                | Command::NewPage(_)
                | Command::AddSidebarPageShortcut
                | Command::DuplicateSidebarPage(_)
                | Command::DuplicatePage
                | Command::RestoreVersion(_)
                | Command::SetPageIcon(_)
                | Command::PageCover(
                    super::cover::CoverAction::Change(_, _)
                        | super::cover::CoverAction::Focus(_, _)
                )
                | Command::ToggleFullWidth
                | Command::ToggleSmallText
                | Command::SetFontStyle(_)
                | Command::TogglePageToc
                | Command::TogglePageDiscussions
                | Command::TogglePageArchive
                | Command::AddPageComment
                | Command::DeletePageComment(_)
                | Command::AddInlineComment
                | Command::DeleteInlineComment(_)
                | Command::CompleteOnboarding(_)
                | Command::ApplyTemplate(_)
                | Command::ApplyCustomTemplate(_)
        )
    }

    /// Commands refused while the current page is locked. One list, consumed
    /// by `apply_commands`.
    pub(super) fn blocked_when_locked(&self) -> bool {
        matches!(
            self,
            Command::DeletePage(_)
                | Command::Sidebar(SidebarCmd::ToggleFavorite(_))
                | Command::SetDatabaseDisplay(_)
                | Command::OpenSlash { .. }
                | Command::SetBlockKind(_, _)
                | Command::SetBlockColor { .. }
                | Command::ApplyMarkdown { .. }
                | Command::InsertBlockAfter(_)
                | Command::AppendBlock
                | Command::AddBlock { .. }
                | Command::SplitBlock(_)
                | Command::BackspaceEmptyBlock(_)
                | Command::StartBlockDrag(_)
                | Command::HoverBlockDrag { .. }
                | Command::DropBlock
                | Command::DeleteBlock(_)
                | Command::SetSelectedBlocksKind(_)
                | Command::DuplicateBlockSelection
                | Command::DuplicateBlock(_)
                | Command::DeleteBlockSelection
                | Command::ToggleBlockTextFormat { .. }
                | Command::SetBlockTextColor { .. }
                | Command::SetSelectedBlocksTextColor(_)
                | Command::ClearSelectedBlocksFormatting
                | Command::ClearBlockTextFormatting { .. }
                | Command::SetBlockTextLink { .. }
                | Command::SetSelectedBlocksLink(_)
                | Command::MarkBlockTextEquation { .. }
                | Command::ToggleBlockReaction { .. }
                | Command::ToggleSelectedBlocksReaction(_)
                | Command::ToggleTodo(_)
                | Command::CycleStatus(_)
                | Command::AddRow
                | Command::SetDatabaseCell { .. }
                | Command::AddDatabaseRow { .. }
                | Command::DeleteDatabaseRow { .. }
                | Command::AddDatabaseProperty { .. }
                | Command::RenameDatabaseProperty { .. }
                | Command::DeleteDatabaseProperty { .. }
                | Command::AddDatabaseOption { .. }
                | Command::AddRelationProperty { .. }
                | Command::SetFormulaExpression { .. }
                | Command::SetRollupConfig { .. }
                | Command::CreateDatabaseView { .. }
                | Command::SetPageIcon(_)
                | Command::DuplicatePage
                | Command::RestoreVersion(_)
        )
    }

    /// Route a command to the module that owns its transition.
    pub(super) fn family(&self) -> CommandFamily {
        use CommandFamily::*;
        match self {
            Command::SelectPage(_)
            | Command::BeginChildPage(_)
            | Command::ConfirmSidebarChild(_)
            | Command::CancelSidebarChild
            | Command::NewPage(_)
            | Command::DeletePage(_)
            | Command::RestorePage(_)
            | Command::MovePage { .. }
            | Command::Sidebar(SidebarCmd::ToggleExpand(_))
            | Command::Sidebar(SidebarCmd::ToggleFavorite(_))
            | Command::OpenSettings
            | Command::CloseSettings
            | Command::OpenOnboarding
            | Command::ChooseInitialWorkspace(_)
            | Command::CloseOnboarding
            | Command::CompleteOnboarding(_)
            | Command::OpenTemplates
            | Command::CloseTemplates
            | Command::ApplyTemplate(_)
            | Command::SaveCurrentPageAsTemplate
            | Command::ApplyCustomTemplate(_)
            | Command::DeleteCustomTemplate(_)
            | Command::ToggleTheme
            | Command::Sidebar(SidebarCmd::Toggle)
            | Command::SetDatabaseDisplay(_)
            | Command::GoBack
            | Command::GoForward
            | Command::GoUpLevel
            | Command::WindowMinimize
            | Command::WindowMaximize
            | Command::WindowClose
            | Command::ToggleFullscreen
            | Command::ToggleHighlightPane
            | Command::ToggleFilters => Navigation,
            Command::OpenLibrary
            | Command::CloseLibrary
            | Command::SetLibraryTab(_)
            | Command::OpenPeek(_)
            | Command::OpenShortcutPeek(_, _)
            | Command::ClosePeek
            | Command::SetPeekMode(_) => Library,
            Command::OpenShare
            | Command::People(_)
            | Command::CloseShare
            | Command::SetInviteInput(_)
            | Command::SetInviteRole(_)
            | Command::SetInviteMessage(_)
            | Command::SendInvites
            | Command::SetGeneralAccess(_)
            | Command::OpenInbox
            | Command::CloseInbox => Sharing,
            Command::SetWorkspaceCreateE2ee(_)
            | Command::OpenE2eeSettings
            | Command::OpenE2eeWorkspaceCreate
            | Command::SetE2eeUnlockInput(_)
            | Command::UnlockE2ee
            | Command::UnlockE2eeWithDevice
            | Command::UseE2eeRecoveryKey
            | Command::LockE2ee
            | Command::EnableE2eeWorkspace
            | Command::DismissE2eeRecoveryKey
            | Command::CopyE2eeRecoveryKey
            | Command::RefreshE2eeDevices
            | Command::CopyPairingRequest
            | Command::SetPairingRequest(_)
            | Command::ApprovePairing
            | Command::StartE2eeVerification(_)
            | Command::AckE2eeVerification(_)
            | Command::ConfirmE2eeVerification(_)
            | Command::SelectE2eeRevocation(_)
            | Command::ConfirmE2eeRevocation(_) => E2ee,
            Command::OpenSlash { .. }
            | Command::CloseSlash
            | Command::ClearSlashDismissed
            | Command::SetBlockKind(_, _)
            | Command::SetBlockColor { .. }
            | Command::DropImageFiles(..)
            | Command::InsertImageBlocks(..)
            | Command::RelocateImage { .. }
            | Command::ResizeImageBlock { .. }
            | Command::OpenImageViewer { .. }
            | Command::CloseImageViewer
            | Command::OpenVideoViewer
            | Command::CloseVideoViewer
            | Command::UploadPageVideo
            | Command::PlayPageVideo(_)
            | Command::SetImageCrop { .. }
            | Command::DownloadImageBlock { .. }
            | Command::ApplyMarkdown { .. }
            | Command::InsertBlockAfter(_)
            | Command::AppendBlock
            | Command::AddBlock { .. }
            | Command::StartBlockDrag(_)
            | Command::HoverBlockDrag { .. }
            | Command::DropBlock
            | Command::CancelBlockDrag
            | Command::SplitBlock(_)
            | Command::BackspaceEmptyBlock(_)
            | Command::ClearBlockFocus
            | Command::SelectAllBlocks
            | Command::CopyBlockSelection
            | Command::DragBlockSelection(_)
            | Command::ClearBlockSelection
            | Command::SetSelectedBlocksKind(_)
            | Command::DuplicateBlockSelection
            | Command::DuplicateBlock(_)
            | Command::DeleteBlockSelection
            | Command::ToggleBlockToolbarPanel(_)
            | Command::CloseBlockToolbarPanel
            | Command::ToggleBlockTextFormat { .. }
            | Command::SetBlockTextColor { .. }
            | Command::SetSelectedBlocksTextColor(_)
            | Command::ClearSelectedBlocksFormatting
            | Command::ClearBlockTextFormatting { .. }
            | Command::SetBlockTextLink { .. }
            | Command::SetSelectedBlocksLink(_)
            | Command::MarkBlockTextEquation { .. }
            | Command::ToggleBlockReaction { .. }
            | Command::ToggleSelectedBlocksReaction(_)
            | Command::SetInlineLinkInput(_)
            | Command::SetInlineSelection { .. }
            | Command::ClearInlineSelection
            | Command::SetInlineCommentAttachment(_)
            | Command::SetInlineCommentStatus(_)
            | Command::ToggleInlineCommentMentions
            | Command::MentionInlineComment(_)
            | Command::CopyBlockText { .. }
            | Command::DeleteBlock(_)
            | Command::ToggleTodo(_)
            | Command::CycleStatus(_)
            | Command::AddRow
            | Command::SetDatabaseCell { .. }
            | Command::AddDatabaseRow { .. }
            | Command::DeleteDatabaseRow { .. }
            | Command::AddDatabaseProperty { .. }
            | Command::RenameDatabaseProperty { .. }
            | Command::DeleteDatabaseProperty { .. }
            | Command::AddDatabaseOption { .. }
            | Command::AddRelationProperty { .. }
            | Command::SetFormulaExpression { .. }
            | Command::SetRollupConfig { .. }
            | Command::CreateDatabaseView { .. } => Blocks,
            Command::ResetWorkspace
            | Command::Undo
            | Command::Redo
            | Command::DuplicateSidebarPage(_)
            | Command::DuplicatePage
            | Command::Reload
            | Command::CopyLink
            | Command::CopyPageLink(_)
            | Command::CopyPageName
            | Command::CloseAll
            | Command::ToggleWorkspaceConflictCompare
            | Command::ResolveWorkspaceConflict(_)
            | Command::RequestRemoteWorkspaceConflict
            | Command::ConfirmRemoteWorkspaceConflict
            | Command::CancelRemoteWorkspaceConflict => Workspace,
            Command::OpenNewTab
            | Command::CloseNewTab
            | Command::SetNewTabQuery(_)
            | Command::SetNewTabSelected(_)
            | Command::MoveNewTabSelection(_)
            | Command::ActivateNewTab(_)
            | Command::ActivateSelectedNewTab
            | Command::SelectTab(_)
            | Command::CloseTab(_)
            | Command::PreviousTab
            | Command::NextTab
            | Command::ReopenClosedTab => Tabs,
            Command::Ai(_) => Ai,
            Command::Search(_) => Search,
            Command::SetSettingsPage(_)
            | Command::SetSettingsQuery(_)
            | Command::SetSettingsStatus(_)
            | Command::ExportWorkspace
            | Command::CreateLandingPage
            | Command::PickWorkspaceIcon { .. }
            | Command::ImportWorkspace(_)
            | Command::ExportMembers
            | Command::Account(_)
            | Command::PickAccountAvatar
            | Command::SetAccountName(_)
            | Command::ConfirmAccountDeletion(_)
            | Command::SetAccountConfirmation(_)
            | Command::SetDevicePreferences(_)
            | Command::Dictionary(_)
            | Command::PreviewNotification
            | Command::DismissNotification
            | Command::OpenShortcuts
            | Command::CloseShortcuts
            | Command::ZoomIn
            | Command::ZoomOut
            | Command::ZoomReset
            | Command::ToggleWorkspaceMenu
            | Command::CloseWorkspaceMenu
            | Command::SetSidebarCustomize(_)
            | Command::OpenSidebarMenu(_)
            | Command::CloseSidebarMenu
            | Command::AddSidebarShortcut(_, _)
            | Command::AddSidebarPageShortcut
            | Command::AddSidebarSection(_, _)
            | Command::Sidebar(SidebarCmd::ToggleSectionHidden(_))
            | Command::Sidebar(SidebarCmd::ToggleShortcutHidden(_, _))
            | Command::RemoveSidebarSection(_)
            | Command::RemoveSidebarShortcut(_, _)
            | Command::RenameSidebarSection(_, _)
            | Command::RenameSidebarShortcut(_, _, _)
            | Command::Sidebar(SidebarCmd::MoveSection(_, _))
            | Command::Sidebar(SidebarCmd::MoveToTab(_, _, _))
            | Command::Sidebar(SidebarCmd::SectionLimit(_, _))
            | Command::Sidebar(SidebarCmd::ShortcutOpen(_, _, _))
            | Command::Sidebar(SidebarCmd::ShortcutPanel(_, _, _))
            | Command::Sidebar(SidebarCmd::MoveShortcut(_, _, _, _))
            | Command::Sidebar(SidebarCmd::SetShowExcluded(_))
            | Command::Sidebar(SidebarCmd::ToggleNav(_))
            | Command::Sidebar(SidebarCmd::AddTab)
            | Command::Sidebar(SidebarCmd::AddPreset(_))
            | Command::Sidebar(SidebarCmd::RestoreHomeTab)
            | Command::Sidebar(SidebarCmd::ResetPresetTab(_))
            | Command::Sidebar(SidebarCmd::RenameTab(_, _, _))
            | Command::Sidebar(SidebarCmd::EditPreset(_))
            | Command::Sidebar(SidebarCmd::DuplicatePreset)
            | Command::Sidebar(SidebarCmd::DiscardPreset)
            | Command::Sidebar(SidebarCmd::SavePreset)
            | Command::Sidebar(SidebarCmd::DeletePreset(_))
            | Command::Sidebar(SidebarCmd::PresetName(_))
            | Command::Sidebar(SidebarCmd::PresetIcon(_))
            | Command::Sidebar(SidebarCmd::PresetDefault(_))
            | Command::Sidebar(SidebarCmd::PublishedPresetDefault(_, _))
            | Command::Sidebar(SidebarCmd::SwitchTab(_))
            | Command::Sidebar(SidebarCmd::RemoveTab(_))
            | Command::OpenWorkspaceCreate
            | Command::OpenWorkspaceRename
            | Command::CloseWorkspaceDialog
            | Command::SetWorkspaceName(_)
            | Command::SetWorkspaceIcon(_)
            | Command::ConfirmWorkspaceDialog
            | Command::SwitchWorkspace(_)
            | Command::DeleteWorkspace(..)
            | Command::OpenAppMenu
            | Command::CloseAppMenu
            | Command::ToggleComposeMenu
            | Command::CloseComposeMenu
            | Command::ToggleGridMenu
            | Command::CloseGridMenu => Settings,
            Command::OpenIconPicker
            | Command::CloseIconPicker
            | Command::SetIconTab(_)
            | Command::SetIconQuery(_)
            | Command::SetIconCategory(_)
            | Command::PushRecentEmoji(_)
            | Command::OpenCustomEmoji
            | Command::CloseCustomEmoji
            | Command::SetCustomEmojiName(_)
            | Command::SetCustomEmojiSource(_)
            | Command::PickCustomEmojiFile
            | Command::PasteCustomEmoji
            | Command::SaveCustomEmoji
            | Command::SetUploadSource(_)
            | Command::PickPageIconFile
            | Command::PastePageIcon
            | Command::UploadPageIcon
            | Command::OpenDiscussion(_)
            | Command::CloseDiscussion
            | Command::OpenBlockComments(_)
            | Command::OpenBlockCommentsAt(_, _)
            | Command::CloseBlockComments
            | Command::OpenPageComment
            | Command::ClosePageComment
            | Command::PageCover(_)
            | Command::PickCommentAttachment
            | Command::ToggleCommentResolved(_)
            | Command::ToggleCommentRead(_)
            | Command::ToggleCommentMuted(_)
            | Command::CopyCommentLink(_)
            | Command::ToggleCommentReaction { .. }
            | Command::BeginEditComment(_)
            | Command::SetEditCommentInput(_)
            | Command::SaveCommentEdit
            | Command::CancelCommentEdit
            | Command::SetPageIcon(_)
            | Command::OpenPageActions
            | Command::ClosePageActions
            | Command::CopyPageContents
            | Command::ToggleFullWidth
            | Command::ToggleSmallText
            | Command::SetFontStyle(_)
            | Command::TogglePageToc
            | Command::TogglePageDiscussions
            | Command::TogglePageInlineComments
            | Command::BeginRenamePage(_)
            | Command::SetPageRenameInput(_)
            | Command::CommitPageRename
            | Command::CancelPageRename
            | Command::TogglePageArchive
            | Command::SetCommentInput(_)
            | Command::BeginReply(_)
            | Command::CancelReply
            | Command::HoverComment(_)
            | Command::AddPageComment
            | Command::DeletePageComment(_)
            | Command::DeleteInlineComment(_)
            | Command::SetInlineCommentBlock(_)
            | Command::SetInlineCommentInput(_)
            | Command::AddInlineComment
            | Command::SetPageStatus(_)
            | Command::OpenVersionHistory
            | Command::CloseVersionHistory
            | Command::SetVersionSelected(_)
            | Command::RestoreVersion(_)
            | Command::TogglePageOffline(_)
            | Command::ToggleAvailableOffline
            | Command::ToggleLockPage => PageActions,
            Command::CrdtTextChanged { .. } | Command::CrdtCursor { .. } => Crdt,
            Command::Server(_) => Server,
            Command::NoOp => NoOp,
        }
    }
}
