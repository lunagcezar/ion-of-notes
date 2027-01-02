//! Semantic accessibility tree for the Android TalkBack bridge (spec 0680).
//!
//! eframe/egui cannot enable AccessKit on `android-native-activity`, so the
//! Android build maps the active workspace and surfaces into a compact
//! AccessKit tree. The tree gives TalkBack meaningful labels, roles, values
//! and actions for the page title, sidebar links, block editors, save status,
//! main buttons and settings navigation.

use std::collections::BTreeMap;

use egui::accesskit::{
    Action, ActionData, ActionRequest, Live, Node, NodeId, Rect as AccessRect, Role, Toggled,
    TreeId, TreeInfo, TreeUpdate,
};
use egui::{Pos2, Rect};

use crate::ui::commands::{
    Command, InitialWorkspaceChoice, SearchCommand, ServerCommand, SidebarCmd, SignInStep,
};
use crate::ui::constants::{
    DIALOG_INSET, ROW_HEIGHT, SETTINGS_CONTENT_PADDING, SETTINGS_MAX_HEIGHT, SETTINGS_MAX_WIDTH,
    SETTINGS_RAIL_WIDTH, SIDEBAR_WIDTH, SPACE_8, SPACE_16, SPACE_24, TITLE_BAR_HEIGHT,
};
use crate::ui::e2ee::editor::Intent as EncryptedIntent;

use super::app::IonOfNotesApp;
use super::dialogs::SETTINGS_NAV;

const ROOT_KEY: &str = "root";

#[derive(Clone, Debug)]
enum Target {
    SelectPage(String),
    OpenSettings,
    CloseSettings,
    SetSettingsPage(String),
    OpenLibrary,
    CloseLibrary,
    OpenShare,
    CloseShare,
    OpenInbox,
    CloseInbox,
    OpenShortcuts,
    CloseShortcuts,
    OpenSearch,
    CloseSearch,
    OpenNewTab,
    CloseNewTab,
    SelectTab(usize),
    CloseTab(usize),
    OpenPageActions,
    ClosePageActions,
    OpenVersionHistory,
    CloseVersionHistory,
    CopyPageContents,
    ToggleSidebar,
    ToggleSidebarCustomize(bool),
    ToggleFavorite(String),
    ToggleWorkspaceMenu,
    OpenAppMenu,
    CopyLink,
    BeginRenamePage(String),
    AppendBlock,
    SetSettingsQuery,
    ChooseInitialWorkspace(InitialWorkspaceChoice),
    CloseOnboarding,
    CompleteOnboarding(String),
    SetServerUrl,
    SetServerEmail,
    ServerAction(ServerCommand),
    Block { page_id: String, block_id: String },
    Todo(String),
    OpenEncryptionSettings,
    EncryptedEnable,
    EncryptedRefresh,
    EncryptedNewPage,
    EncryptedSelectPage(String),
    EncryptedAddBlock { page_id: String },
    EncryptedSave,
    EncryptedTitle { page_id: String },
    EncryptedBlock { page_id: String, block_id: String },
    EncryptedConflictCompare,
    EncryptedConflictSaveNew,
    EncryptedConflictReload,
    EncryptedConflictConfirmReload,
    EncryptedConflictCancelReload,
    WorkspaceConflictCompare,
    WorkspaceConflictKeepLocal,
    WorkspaceConflictSaveCopy,
    WorkspaceConflictRemoteRequest,
    WorkspaceConflictRemoteConfirm,
    WorkspaceConflictRemoteCancel,
    EncryptedRecoverDevice { page_id: String, device_id: String },
}

struct ActionSpec<'a> {
    key: &'a str,
    role: Role,
    rect: Rect,
    label: &'a str,
    description: Option<&'a str>,
    target: Target,
}

struct AccessibilitySnapshot {
    tree: TreeUpdate,
    targets: BTreeMap<NodeId, Target>,
}

struct TreeBuilder {
    nodes: Vec<(NodeId, Node)>,
    targets: BTreeMap<NodeId, Target>,
    scale: f32,
}

impl TreeBuilder {
    fn new(scale: f32) -> Self {
        Self {
            nodes: Vec::new(),
            targets: BTreeMap::new(),
            scale: scale.max(0.1),
        }
    }

    fn id(key: &str) -> NodeId {
        // Stable non-zero 64-bit ids so TalkBack keeps focus across updates.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in key.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        NodeId(0x8000_0000_0000_0000 | (hash & 0x7fff_ffff_ffff_ffff))
    }

    fn bounds(&self, rect: Rect) -> AccessRect {
        AccessRect {
            x0: f64::from(rect.min.x * self.scale),
            y0: f64::from(rect.min.y * self.scale),
            x1: f64::from(rect.max.x * self.scale),
            y1: f64::from(rect.max.y * self.scale),
        }
    }

    fn node(
        &mut self,
        key: &str,
        role: Role,
        rect: Rect,
        label: Option<&str>,
        value: Option<&str>,
        description: Option<&str>,
    ) -> NodeId {
        let id = Self::id(key);
        let mut node = Node::new(role);
        if let Some(label) = label.filter(|text| !text.is_empty()) {
            node.set_label(label);
            // AccessKit exposes a `Label` role's value as the Android content
            // description; mirror the title into value so TalkBack reads it.
            if role == Role::Label && value.is_none_or(|text| text.is_empty()) {
                node.set_value(label);
            }
        }
        if let Some(value) = value.filter(|text| !text.is_empty()) {
            node.set_value(value);
        }
        if let Some(description) = description.filter(|text| !text.is_empty()) {
            node.set_description(description);
        }
        node.set_bounds(self.bounds(rect));
        self.nodes.push((id, node));
        id
    }

    fn action(
        &mut self,
        key: &str,
        role: Role,
        rect: Rect,
        label: &str,
        description: Option<&str>,
        target: Target,
    ) -> NodeId {
        self.action_with(
            ActionSpec {
                key,
                role,
                rect,
                label,
                description,
                target,
            },
            &[Action::Click],
        )
    }

    fn action_with(&mut self, spec: ActionSpec<'_>, actions: &[Action]) -> NodeId {
        let id = self.node(
            spec.key,
            spec.role,
            spec.rect,
            Some(spec.label),
            None,
            spec.description,
        );
        if let Some((_, node)) = self
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == id)
        {
            for action in actions {
                node.add_action(*action);
            }
        }
        self.targets.insert(id, spec.target);
        id
    }

    fn container(
        &mut self,
        key: &str,
        role: Role,
        rect: Rect,
        label: Option<&str>,
        children: Vec<NodeId>,
    ) -> NodeId {
        let id = self.node(key, role, rect, label, None, None);
        if let Some((_, node)) = self
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == id)
        {
            node.set_children(children);
        }
        id
    }

    fn finish(self, root: NodeId, children: Vec<NodeId>) -> AccessibilitySnapshot {
        let mut builder = self;
        if let Some((_, node)) = builder
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == root)
        {
            node.set_children(children);
        }
        AccessibilitySnapshot {
            tree: TreeUpdate {
                nodes: builder.nodes,
                tree: Some(TreeInfo::new(root)),
                tree_id: TreeId::ROOT,
                focus: root,
            },
            targets: builder.targets,
        }
    }
}

fn block_kind_role(kind: crate::model::BlockKind) -> Role {
    use crate::model::BlockKind;
    match kind {
        BlockKind::Todo => Role::CheckBox,
        BlockKind::Divider => Role::Label,
        BlockKind::Image => Role::Image,
        BlockKind::ChildPage => Role::Link,
        _ => Role::MultilineTextInput,
    }
}

fn block_height(block: &crate::model::Block) -> f32 {
    use crate::model::BlockKind;
    match block.kind {
        BlockKind::Divider => 20.0,
        BlockKind::Heading1 => 48.0,
        BlockKind::Heading2 => 40.0,
        BlockKind::Heading3 | BlockKind::Heading4 => 34.0,
        BlockKind::Callout | BlockKind::Quote => 56.0,
        _ if block.text.chars().count() > 80 => 56.0,
        _ => 34.0,
    }
}

fn find_block_text(blocks: &mut [crate::model::Block], id: &str, text: &str) -> bool {
    for block in blocks {
        if block.id == id {
            if !block.supports_plain_text_editing() {
                return false;
            }
            if let Some(span) = block.rich_text.first_mut() {
                span.set_plain_text(text);
                block.text = text.to_string();
            } else {
                block.apply_plain_text(text);
            }
            return true;
        }
        if find_block_text(&mut block.children, id, text) {
            return true;
        }
    }
    false
}

impl IonOfNotesApp {
    fn accessibility_snapshot(
        &self,
        content: Rect,
        pixels_per_point: f32,
    ) -> AccessibilitySnapshot {
        let mut tree = TreeBuilder::new(pixels_per_point);
        let root = TreeBuilder::id(ROOT_KEY);
        let mut root_children = Vec::new();

        if self.first_run_setup && !self.settings.open {
            root_children.push(self.accessibility_first_run(&mut tree, content));
        } else if self.onboarding_open {
            root_children.push(self.accessibility_onboarding(&mut tree, content));
        } else if self.settings.open {
            if let Some(dialog) = self.accessibility_settings(&mut tree, content) {
                root_children.push(dialog);
            }
        } else if self.library_open {
            root_children.push(self.accessibility_library(&mut tree, content));
        } else if self.sharing.open {
            root_children.push(self.accessibility_share(&mut tree, content));
        } else if self.inbox_open {
            root_children.push(self.accessibility_simple_dialog(
                &mut tree,
                content,
                "inbox",
                "Inbox",
                "Close inbox",
                Target::CloseInbox,
            ));
        } else if self.search.open {
            root_children.push(self.accessibility_search(&mut tree, content));
        } else if self.page_actions_open {
            root_children.push(self.accessibility_page_actions(&mut tree, content));
        } else if self.version_history_open {
            root_children.push(self.accessibility_version_history(&mut tree, content));
        } else if self.shortcuts_open {
            root_children.push(self.accessibility_simple_dialog(
                &mut tree,
                content,
                "shortcuts",
                "Keyboard shortcuts",
                "Close keyboard shortcuts",
                Target::CloseShortcuts,
            ));
        } else if self.new_tab_open {
            root_children.push(self.accessibility_simple_dialog(
                &mut tree,
                content,
                "new-tab",
                "New tab",
                "Close new tab",
                Target::CloseNewTab,
            ));
        }

        root_children.push(self.accessibility_topbar(&mut tree, content));
        if self.sidebar_open {
            root_children.push(self.accessibility_sidebar(&mut tree, content));
        }
        root_children.push(self.accessibility_main(&mut tree, content));

        let root_node = tree.node(
            ROOT_KEY,
            Role::Window,
            content,
            Some(&self.workspace.name),
            None,
            None,
        );
        debug_assert_eq!(root_node, root);
        tree.finish(root, root_children)
    }

    /// Build the Android TalkBack semantic tree for the current UI state.
    pub fn accessibility_tree(&self, content: Rect, pixels_per_point: f32) -> TreeUpdate {
        self.accessibility_snapshot(content, pixels_per_point).tree
    }

    /// Apply one Android accessibility action against the current UI state.
    pub fn apply_accessibility_action(
        &mut self,
        request: &ActionRequest,
        content: Rect,
        pixels_per_point: f32,
        ctx: &egui::Context,
    ) -> bool {
        let snapshot = self.accessibility_snapshot(content, pixels_per_point);
        let Some(target) = snapshot.targets.get(&request.target_node).cloned() else {
            return false;
        };
        let mut commands = Vec::new();
        match (request.action, target) {
            (Action::Click, Target::SelectPage(id)) => commands.push(Command::SelectPage(id)),
            (Action::Click, Target::OpenSettings) => commands.push(Command::OpenSettings),
            (Action::Click, Target::CloseSettings) => commands.push(Command::CloseSettings),
            (Action::Click, Target::SetSettingsPage(page)) => {
                commands.push(Command::SetSettingsPage(page));
            }
            (Action::Click, Target::OpenLibrary) => commands.push(Command::OpenLibrary),
            (Action::Click, Target::CloseLibrary) => commands.push(Command::CloseLibrary),
            (Action::Click, Target::OpenShare) => commands.push(Command::OpenShare),
            (Action::Click, Target::CloseShare) => commands.push(Command::CloseShare),
            (Action::Click, Target::OpenInbox) => commands.push(Command::OpenInbox),
            (Action::Click, Target::CloseInbox) => commands.push(Command::CloseInbox),
            (Action::Click, Target::OpenShortcuts) => commands.push(Command::OpenShortcuts),
            (Action::Click, Target::CloseShortcuts) => commands.push(Command::CloseShortcuts),
            (Action::Click, Target::OpenSearch) => {
                commands.push(Command::Search(SearchCommand::OpenSearch));
            }
            (Action::Click, Target::CloseSearch) => {
                commands.push(Command::Search(SearchCommand::CloseSearch));
            }
            (Action::Click, Target::OpenNewTab) => commands.push(Command::OpenNewTab),
            (Action::Click, Target::CloseNewTab) => commands.push(Command::CloseNewTab),
            (Action::Click, Target::SelectTab(index)) => commands.push(Command::SelectTab(index)),
            (Action::Click, Target::CloseTab(index)) => commands.push(Command::CloseTab(index)),
            (Action::Click, Target::OpenPageActions) => commands.push(Command::OpenPageActions),
            (Action::Click, Target::ClosePageActions) => commands.push(Command::ClosePageActions),
            (Action::Click, Target::OpenVersionHistory) => {
                commands.push(Command::OpenVersionHistory);
            }
            (Action::Click, Target::CloseVersionHistory) => {
                commands.push(Command::CloseVersionHistory);
            }
            (Action::Click, Target::CopyPageContents) => commands.push(Command::CopyPageContents),
            (Action::Click, Target::ToggleSidebar) => {
                commands.push(Command::Sidebar(SidebarCmd::Toggle));
            }
            (Action::Click, Target::ToggleSidebarCustomize(enabled)) => {
                commands.push(Command::SetSidebarCustomize(enabled));
            }
            (Action::Click, Target::ToggleFavorite(id)) => {
                commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(id)));
            }
            (Action::Click, Target::ToggleWorkspaceMenu) => {
                commands.push(Command::ToggleWorkspaceMenu);
            }
            (Action::Click, Target::OpenAppMenu) => commands.push(Command::OpenAppMenu),
            (Action::Click, Target::CopyLink) => commands.push(Command::CopyLink),
            (Action::Click, Target::BeginRenamePage(id)) => {
                if !self.workspace.page(&id).is_some_and(|page| page.editable()) {
                    return false;
                }
                commands.push(Command::BeginRenamePage(id));
            }
            (Action::Click, Target::AppendBlock) => {
                if !self
                    .workspace
                    .page(&self.current_page)
                    .is_some_and(|page| page.editable())
                {
                    return false;
                }
                commands.push(Command::AppendBlock);
            }
            (Action::SetValue, Target::SetSettingsQuery) => {
                if let Some(ActionData::Value(text)) = &request.data {
                    commands.push(Command::SetSettingsQuery(text.to_string()));
                } else {
                    return false;
                }
            }
            (Action::Click, Target::ChooseInitialWorkspace(choice)) => {
                commands.push(Command::ChooseInitialWorkspace(choice));
            }
            (Action::Click, Target::CloseOnboarding) => commands.push(Command::CloseOnboarding),
            (Action::Click, Target::CompleteOnboarding(choice)) => {
                commands.push(Command::CompleteOnboarding(choice));
            }
            (Action::SetValue, Target::SetServerUrl) => {
                if let Some(ActionData::Value(text)) = &request.data {
                    commands.push(Command::Server(ServerCommand::SetServerUrl(
                        text.to_string(),
                    )));
                } else {
                    return false;
                }
            }
            (Action::SetValue, Target::SetServerEmail) => {
                if let Some(ActionData::Value(text)) = &request.data {
                    commands.push(Command::Server(ServerCommand::SetServerEmail(
                        text.to_string(),
                    )));
                } else {
                    return false;
                }
            }
            (Action::Click, Target::ServerAction(command)) => {
                commands.push(Command::Server(command));
            }
            (Action::Click | Action::Focus, Target::Block { page_id, block_id }) => {
                if page_id != self.current_page {
                    return false;
                }
                let Some(page) = self.workspace.page(&page_id).filter(|page| page.editable())
                else {
                    return false;
                };
                if !page_contains_block(&page.blocks, &block_id) {
                    return false;
                }
                self.focus_block = Some(block_id);
                self.focus_block_at_end = true;
                #[cfg(target_os = "android")]
                crate::android::request_keyboard();
                ctx.request_repaint();
                return true;
            }
            (Action::SetValue, Target::Block { page_id, block_id }) => {
                let Some(ActionData::Value(text)) = &request.data else {
                    return false;
                };
                if page_id != self.current_page {
                    return false;
                }
                let Some(page) = self
                    .workspace
                    .page_mut(&page_id)
                    .filter(|page| page.editable())
                else {
                    return false;
                };
                if !find_block_text(&mut page.blocks, &block_id, text) {
                    return false;
                }
                commands.push(Command::CrdtTextChanged {
                    page_id,
                    block_id,
                    text: text.to_string(),
                });
            }
            (Action::Click, Target::Todo(block_id)) => {
                if !self.workspace.page(&self.current_page).is_some_and(|page| {
                    page.editable() && page_contains_block(&page.blocks, &block_id)
                }) {
                    return false;
                }
                commands.push(Command::ToggleTodo(block_id));
            }
            (Action::Click, Target::OpenEncryptionSettings) => {
                commands.push(Command::OpenE2eeSettings);
            }
            (Action::Click, Target::EncryptedEnable) => {
                self.apply_encrypted_editor_intent(EncryptedIntent::Enable, ctx);
                ctx.request_repaint();
                return true;
            }
            (Action::Click, Target::EncryptedRefresh) => {
                let now = ctx.input(|input| input.time);
                self.refresh_encrypted_pages(now, true);
                ctx.request_repaint();
                return true;
            }
            (Action::Click, Target::EncryptedNewPage) => {
                let now = ctx.input(|input| input.time);
                let created = self.e2ee.editor.new_accessibility_page(now);
                if created {
                    ctx.request_repaint();
                }
                return created;
            }
            (Action::Click, Target::EncryptedSelectPage(page_id)) => {
                let selected = self.e2ee.editor.select_accessibility_page(&page_id);
                if selected {
                    ctx.request_repaint();
                }
                return selected;
            }
            (Action::Click, Target::EncryptedAddBlock { page_id }) => {
                let now = ctx.input(|input| input.time);
                let added = self.e2ee.editor.append_accessibility_block(&page_id, now);
                if added {
                    ctx.request_repaint();
                }
                return added;
            }
            (Action::Click, Target::EncryptedSave) => {
                self.apply_encrypted_editor_intent(EncryptedIntent::Save, ctx);
                ctx.request_repaint();
                return true;
            }
            (Action::Click, Target::EncryptedConflictCompare) => {
                let changed = self.e2ee.editor.toggle_conflict_compare();
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::EncryptedConflictSaveNew) => {
                let now = ctx.input(|input| input.time);
                let unlocked = self.e2ee.unlocked();
                let changed = self
                    .e2ee
                    .editor
                    .save_conflict_draft_as_new_page(now, unlocked);
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::EncryptedConflictReload) => {
                let changed = self.e2ee.editor.request_reload_conflict_remote_version();
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::EncryptedConflictConfirmReload) => {
                let changed = self.e2ee.editor.confirm_reload_conflict_remote_version();
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::EncryptedConflictCancelReload) => {
                let changed = self.e2ee.editor.cancel_reload_conflict_remote_version();
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::WorkspaceConflictCompare) => {
                commands.push(Command::ToggleWorkspaceConflictCompare);
            }
            (Action::Click, Target::WorkspaceConflictKeepLocal) => {
                commands.push(Command::ResolveWorkspaceConflict(
                    crate::model::ConflictResolution::KeepLocal,
                ));
            }
            (Action::Click, Target::WorkspaceConflictSaveCopy) => {
                commands.push(Command::ResolveWorkspaceConflict(
                    crate::model::ConflictResolution::SaveAsCopy,
                ));
            }
            (Action::Click, Target::WorkspaceConflictRemoteRequest) => {
                if self.conflict_confirm_remote {
                    return false;
                }
                commands.push(Command::RequestRemoteWorkspaceConflict);
            }
            (Action::Click, Target::WorkspaceConflictRemoteConfirm) => {
                commands.push(Command::ConfirmRemoteWorkspaceConflict);
            }
            (Action::Click, Target::WorkspaceConflictRemoteCancel) => {
                commands.push(Command::CancelRemoteWorkspaceConflict);
            }
            (Action::Click, Target::EncryptedRecoverDevice { page_id, device_id }) => {
                self.apply_encrypted_editor_intent(
                    EncryptedIntent::RecoverDevice { page_id, device_id },
                    ctx,
                );
                ctx.request_repaint();
                return true;
            }
            (Action::Click, Target::EncryptedTitle { page_id }) => {
                let id = egui::Id::unique(("encrypted_title", &page_id));
                ctx.memory_mut(|memory| memory.request_focus(id));
                #[cfg(target_os = "android")]
                crate::android::request_keyboard();
                ctx.request_repaint();
                return true;
            }
            (Action::SetValue, Target::EncryptedTitle { page_id }) => {
                let Some(ActionData::Value(text)) = &request.data else {
                    return false;
                };
                let now = ctx.input(|input| input.time);
                let changed = self
                    .e2ee
                    .editor
                    .set_accessibility_text(&page_id, None, text, now);
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            (Action::Click, Target::EncryptedBlock { page_id, block_id }) => {
                let id = egui::Id::unique(("encrypted_block", page_id.as_str(), &block_id));
                ctx.memory_mut(|memory| memory.request_focus(id));
                #[cfg(target_os = "android")]
                crate::android::request_keyboard();
                ctx.request_repaint();
                return true;
            }
            (Action::SetValue, Target::EncryptedBlock { page_id, block_id }) => {
                let Some(ActionData::Value(text)) = &request.data else {
                    return false;
                };
                let now = ctx.input(|input| input.time);
                let changed =
                    self.e2ee
                        .editor
                        .set_accessibility_text(&page_id, Some(&block_id), text, now);
                if changed {
                    ctx.request_repaint();
                }
                return changed;
            }
            _ => return false,
        }
        if commands.is_empty() {
            return false;
        }
        self.apply_commands(commands, ctx, None, false);
        true
    }

    fn accessibility_topbar(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_min_max(
            Pos2::new(content.left(), content.top()),
            Pos2::new(content.right(), content.top() + TITLE_BAR_HEIGHT),
        );
        let mut children = Vec::new();
        let button = 28.0;
        let y = rect.center().y - button / 2.0;
        let mut x = rect.left() + SPACE_8;
        let push = |tree: &mut TreeBuilder,
                    x: &mut f32,
                    key: &str,
                    label: &str,
                    description: Option<&str>,
                    target: Target,
                    children: &mut Vec<NodeId>| {
            children.push(tree.action(
                key,
                Role::Button,
                Rect::from_min_size(Pos2::new(*x, y), egui::vec2(button, button)),
                label,
                description,
                target,
            ));
            *x += button + SPACE_8;
        };
        push(
            tree,
            &mut x,
            "topbar.menu",
            "Menu",
            Some("Open application menu"),
            Target::OpenAppMenu,
            &mut children,
        );
        push(
            tree,
            &mut x,
            "topbar.sidebar",
            "Toggle sidebar",
            None,
            Target::ToggleSidebar,
            &mut children,
        );
        children.push(tree.action(
            "topbar.search",
            Role::Button,
            Rect::from_min_size(Pos2::new(x, y), egui::vec2(160.0, button)),
            "Search or ask",
            Some("Open search"),
            Target::OpenSearch,
        ));
        x += 160.0 + SPACE_16;
        for (index, tab) in self.tabs.iter().enumerate() {
            let title = self
                .workspace
                .page(tab)
                .map(|page| page.title.as_str())
                .unwrap_or("Untitled");
            let id = tree.action(
                &format!("topbar.tab.{index}"),
                Role::Tab,
                Rect::from_min_size(Pos2::new(x, y), egui::vec2(160.0, button)),
                title,
                None,
                Target::SelectTab(index),
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_selected(index == self.active_tab);
            }
            children.push(id);
            x += 160.0 + SPACE_8;
        }
        children.push(tree.action(
            "topbar.new_tab",
            Role::Button,
            Rect::from_min_size(Pos2::new(x, y), egui::vec2(button, button)),
            "New tab",
            None,
            Target::OpenNewTab,
        ));
        if self.tabs.len() > 1 {
            children.push(tree.action(
                "topbar.close_tab",
                Role::Button,
                Rect::from_min_size(
                    Pos2::new(x + button + SPACE_8, y),
                    egui::vec2(button, button),
                ),
                "Close tab",
                None,
                Target::CloseTab(self.active_tab),
            ));
        }
        let mut right = rect.right() - SPACE_8 - button;
        let mut right_children = Vec::new();
        let push_right = |tree: &mut TreeBuilder,
                          right: &mut f32,
                          key: &str,
                          label: &str,
                          description: Option<&str>,
                          target: Target,
                          children: &mut Vec<NodeId>| {
            children.push(tree.action(
                key,
                Role::Button,
                Rect::from_min_size(Pos2::new(*right, y), egui::vec2(button, button)),
                label,
                description,
                target,
            ));
            *right -= button + SPACE_8;
        };
        push_right(
            tree,
            &mut right,
            "topbar.page_actions",
            "Page actions",
            Some("Open page actions menu"),
            Target::OpenPageActions,
            &mut right_children,
        );
        let favorite = self
            .workspace
            .page(&self.current_page)
            .is_some_and(|page| page.favorite);
        push_right(
            tree,
            &mut right,
            "topbar.favorite",
            if favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            None,
            Target::ToggleFavorite(self.current_page.clone()),
            &mut right_children,
        );
        push_right(
            tree,
            &mut right,
            "topbar.copy_link",
            "Copy link",
            None,
            Target::CopyLink,
            &mut right_children,
        );
        push_right(
            tree,
            &mut right,
            "topbar.share",
            "Share",
            None,
            Target::OpenShare,
            &mut right_children,
        );
        right_children.reverse();
        children.extend(right_children);
        tree.container("topbar", Role::Toolbar, rect, Some("Top bar"), children)
    }

    fn accessibility_sidebar(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_min_max(
            Pos2::new(content.left(), content.top() + TITLE_BAR_HEIGHT),
            Pos2::new(content.left() + SIDEBAR_WIDTH, content.bottom()),
        );
        let mut children = Vec::new();
        let mut y = rect.top() + SPACE_8;
        let width = (SIDEBAR_WIDTH - 2.0 * SPACE_16).max(40.0);
        let x = rect.left() + SPACE_16;
        let push = |tree: &mut TreeBuilder,
                    y: &mut f32,
                    key: &str,
                    role: Role,
                    label: &str,
                    description: Option<&str>,
                    target: Target,
                    selected: Option<bool>,
                    children: &mut Vec<NodeId>| {
            let id = tree.action(
                key,
                role,
                Rect::from_min_size(Pos2::new(x, *y), egui::vec2(width, ROW_HEIGHT)),
                label,
                description,
                target,
            );
            if let Some(selected) = selected
                && let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
            {
                node.set_selected(selected);
            }
            children.push(id);
            *y += ROW_HEIGHT + SPACE_8;
        };
        push(
            tree,
            &mut y,
            "sidebar.workspace",
            Role::Button,
            &self.workspace.name,
            Some("Workspace menu"),
            Target::ToggleWorkspaceMenu,
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.home",
            Role::Button,
            "Home",
            None,
            Target::SelectPage(
                self.workspace
                    .page("p-home")
                    .map(|_| "p-home".to_string())
                    .or_else(|| self.workspace.pages.first().map(|page| page.id.clone()))
                    .unwrap_or_default(),
            ),
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.library",
            Role::Button,
            "Library",
            None,
            Target::OpenLibrary,
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.settings",
            Role::Button,
            "Settings",
            None,
            Target::OpenSettings,
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.inbox",
            Role::Button,
            "Inbox",
            None,
            Target::OpenInbox,
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.shortcuts",
            Role::Button,
            "Keyboard shortcuts",
            None,
            Target::OpenShortcuts,
            None,
            &mut children,
        );
        let section = tree.node(
            "sidebar.pages_section",
            Role::Heading,
            Rect::from_min_size(Pos2::new(x, y), egui::vec2(width, 24.0)),
            Some("Pages"),
            None,
            None,
        );
        children.push(section);
        y += 24.0 + SPACE_8;
        for page in self
            .workspace
            .pages
            .iter()
            .filter(|page| !page.trashed && !page.archived)
        {
            push(
                tree,
                &mut y,
                &format!("sidebar.page.{}", page.id),
                Role::Link,
                &page.title,
                Some("Page"),
                Target::SelectPage(page.id.clone()),
                Some(page.id == self.current_page),
                &mut children,
            );
        }
        let customize_label = if self.sidebar_customize {
            "Done customizing sidebar"
        } else {
            "Customize sidebar"
        };
        push(
            tree,
            &mut y,
            "sidebar.customize",
            Role::Button,
            customize_label,
            None,
            Target::ToggleSidebarCustomize(!self.sidebar_customize),
            None,
            &mut children,
        );
        push(
            tree,
            &mut y,
            "sidebar.invite",
            Role::Button,
            "Invite members",
            Some("Collaborate with your team"),
            Target::OpenShare,
            None,
            &mut children,
        );
        tree.container("sidebar", Role::Pane, rect, Some("Sidebar"), children)
    }

    fn accessibility_main(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        if self.workspace.settings.content_mode == crate::model::WorkspaceContentMode::E2ee {
            return self.accessibility_encrypted_main(tree, content);
        }
        let left = content.left()
            + if self.sidebar_open {
                SIDEBAR_WIDTH
            } else {
                0.0
            };
        let rect = Rect::from_min_max(
            Pos2::new(left, content.top() + TITLE_BAR_HEIGHT),
            content.max,
        );
        let column_left = left + 48.0;
        let column_width = (rect.width() - 96.0).clamp(200.0, 760.0);
        let mut children = Vec::new();
        let page = self.workspace.page(&self.current_page);
        let editable = page.is_some_and(|page| page.editable());
        let title = page.map(|page| page.title.as_str()).unwrap_or("Untitled");
        let title_rect = Rect::from_min_size(
            Pos2::new(column_left, rect.top() + 48.0),
            egui::vec2(column_width, 44.0),
        );
        if editable {
            children.push(tree.action(
                "main.title",
                Role::Heading,
                title_rect,
                title,
                Some("Page title. Double tap to rename."),
                Target::BeginRenamePage(self.current_page.clone()),
            ));
        } else {
            let id = tree.node(
                "main.title",
                Role::Heading,
                title_rect,
                Some(title),
                None,
                Some("Page is read-only"),
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_read_only();
                node.set_disabled();
            }
            children.push(id);
        }
        let status = if let Some(error) = &self.saves.request_error {
            format!("Could not save all edits. Retrying. {error}")
        } else if self.pending_edits.is_pending() || self.saves.local.has_feedback() {
            "Saving changes".to_string()
        } else if let Some(status) = &self.page_status {
            status.clone()
        } else {
            "All changes saved".to_string()
        };
        let status_rect = Rect::from_min_size(
            Pos2::new(column_left, rect.top() + 96.0),
            egui::vec2(column_width, 22.0),
        );
        let status_id = tree.node(
            "main.status",
            Role::Status,
            status_rect,
            Some(&status),
            None,
            Some("Save status"),
        );
        if let Some((_, node)) = tree
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == status_id)
        {
            node.set_live(Live::Polite);
        }
        children.push(status_id);
        let mut y = rect.top() + 136.0;
        if self.confirmation.has_conflicts()
            && let Some(context) = self.confirmation.conflict_context()
        {
            let label = crate::i18n::t("ui_workspace_conflict_heading");
            children.push(tree.node(
                "main.conflict.heading",
                Role::Heading,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 28.0)),
                Some(&label),
                None,
                Some(&crate::i18n::t("ui_workspace_conflict_summary")),
            ));
            y += 32.0;
            let button_width = 190.0;
            let button = |index: usize| {
                Rect::from_min_size(
                    Pos2::new(
                        column_left + (index % 2) as f32 * (button_width + SPACE_8),
                        y + (index / 2) as f32 * (ROW_HEIGHT + SPACE_8),
                    ),
                    egui::vec2(button_width, ROW_HEIGHT),
                )
            };
            children.push(tree.action(
                "main.conflict.compare",
                Role::Button,
                button(0),
                &crate::i18n::t("ui_workspace_conflict_compare"),
                None,
                Target::WorkspaceConflictCompare,
            ));
            children.push(tree.action(
                "main.conflict.keep_local",
                Role::Button,
                button(1),
                &crate::i18n::t("ui_workspace_conflict_keep_local"),
                None,
                Target::WorkspaceConflictKeepLocal,
            ));
            let can_save_copy = crate::model::ConflictPolicy::save_as_copy_supported(
                self.confirmation.conflicts(),
                &context.local,
            );
            if can_save_copy {
                children.push(tree.action(
                    "main.conflict.save_copy",
                    Role::Button,
                    button(2),
                    &crate::i18n::t("ui_workspace_conflict_save_copy"),
                    None,
                    Target::WorkspaceConflictSaveCopy,
                ));
            } else {
                let id = tree.node(
                    "main.conflict.save_copy",
                    Role::Button,
                    button(2),
                    Some(&crate::i18n::t("ui_workspace_conflict_save_copy")),
                    None,
                    None,
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_disabled();
                }
                children.push(id);
            }
            if self.conflict_confirm_remote {
                let id = tree.node(
                    "main.conflict.use_remote",
                    Role::Button,
                    button(3),
                    Some(&crate::i18n::t("ui_workspace_conflict_keep_remote")),
                    None,
                    None,
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_disabled();
                }
                children.push(id);
            } else {
                children.push(tree.action(
                    "main.conflict.use_remote",
                    Role::Button,
                    button(3),
                    &crate::i18n::t("ui_workspace_conflict_keep_remote"),
                    None,
                    Target::WorkspaceConflictRemoteRequest,
                ));
            }
            y += ROW_HEIGHT * 2.0 + SPACE_8 * 2.0;
            if self.conflict_confirm_remote {
                children.push(tree.node(
                    "main.conflict.remote_prompt",
                    Role::Label,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 28.0)),
                    Some(&crate::i18n::t("ui_workspace_conflict_remote_confirm")),
                    None,
                    None,
                ));
                y += 32.0;
                children.push(tree.action(
                    "main.conflict.confirm_remote",
                    Role::Button,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(240.0, ROW_HEIGHT)),
                    &crate::i18n::t("ui_workspace_conflict_confirm_remote"),
                    None,
                    Target::WorkspaceConflictRemoteConfirm,
                ));
                children.push(tree.action(
                    "main.conflict.cancel_remote",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 248.0, y),
                        egui::vec2(140.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::t("ui_workspace_conflict_cancel"),
                    None,
                    Target::WorkspaceConflictRemoteCancel,
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
            if self.conflict_compare {
                for (index, conflict) in self.confirmation.conflicts().iter().enumerate() {
                    let (label, local, remote) = super::conflict_view::conflict_values(
                        conflict,
                        &context.local,
                        &context.remote,
                    );
                    children.push(tree.node(
                        &format!("main.conflict.preview.{index}"),
                        Role::Label,
                        Rect::from_min_size(
                            Pos2::new(column_left, y),
                            egui::vec2(column_width, 28.0),
                        ),
                        Some(&format!("{label}: {local} -> {remote}")),
                        None,
                        Some(&crate::i18n::t("ui_workspace_conflict_compare")),
                    ));
                    y += 32.0;
                }
            }
            y += SPACE_8;
        }
        if let Some(page) = page {
            let page_editable = page.editable();
            let mut blocks = Vec::new();
            collect_blocks(&page.blocks, 0, &mut blocks);
            for (block, depth) in blocks {
                let height = block_height(block);
                let x = column_left + f32::from(depth) * SPACE_24;
                let width = (column_width - f32::from(depth) * SPACE_24).max(80.0);
                let block_rect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(width, height));
                y += height + SPACE_8;
                let key = format!("main.block.{}.{}", page.id, block.id);
                let role = block_kind_role(block.kind);
                let kind_label = block.kind.label();
                match block.kind {
                    crate::model::BlockKind::Todo => {
                        let label = if block.text.trim().is_empty() {
                            "To-do list item"
                        } else {
                            block.text.as_str()
                        };
                        let id = if page_editable {
                            tree.action(
                                &key,
                                role,
                                block_rect,
                                label,
                                Some("To-do list block"),
                                Target::Todo(block.id.clone()),
                            )
                        } else {
                            tree.node(
                                &key,
                                role,
                                block_rect,
                                Some(label),
                                None,
                                Some("To-do list block (read-only)"),
                            )
                        };
                        if let Some((_, node)) = tree
                            .nodes
                            .iter_mut()
                            .find(|(candidate, _)| *candidate == id)
                        {
                            node.set_toggled(Toggled::from(block.checked));
                            if !page_editable {
                                node.set_read_only();
                                node.set_disabled();
                            }
                        }
                        children.push(id);
                    }
                    crate::model::BlockKind::Divider => {
                        children.push(tree.node(
                            &key,
                            Role::Label,
                            block_rect,
                            Some("Divider"),
                            None,
                            None,
                        ));
                    }
                    crate::model::BlockKind::Image => {
                        let label = if block.text.trim().is_empty() {
                            "Image block".to_string()
                        } else {
                            block.text.clone()
                        };
                        children.push(tree.node(
                            &key,
                            Role::Image,
                            block_rect,
                            Some(&label),
                            None,
                            Some("Image block"),
                        ));
                    }
                    crate::model::BlockKind::ChildPage => {
                        let label = if block.text.trim().is_empty() {
                            "Child page".to_string()
                        } else {
                            block.text.clone()
                        };
                        children.push(tree.node(
                            &key,
                            Role::Link,
                            block_rect,
                            Some(&label),
                            None,
                            Some("Child page"),
                        ));
                    }
                    _ => {
                        let label = format!("{kind_label} block");
                        let block_editable = page_editable && block.supports_plain_text_editing();
                        let id = if block_editable {
                            tree.action_with(
                                ActionSpec {
                                    key: &key,
                                    role,
                                    rect: block_rect,
                                    label: &label,
                                    description: Some("Double tap to edit"),
                                    target: Target::Block {
                                        page_id: page.id.clone(),
                                        block_id: block.id.clone(),
                                    },
                                },
                                &[Action::Click, Action::SetValue],
                            )
                        } else {
                            tree.node(
                                &key,
                                role,
                                block_rect,
                                Some(&label),
                                Some(block.text.as_str()),
                                Some("Read-only block"),
                            )
                        };
                        if let Some((_, node)) = tree
                            .nodes
                            .iter_mut()
                            .find(|(candidate, _)| *candidate == id)
                        {
                            if block_editable {
                                node.set_value(block.text.as_str());
                            } else {
                                node.set_read_only();
                                node.set_disabled();
                                if block.text.is_empty() {
                                    node.set_value("Empty block");
                                }
                            }
                        }
                        children.push(id);
                    }
                }
            }
        }
        let add_rect =
            Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(120.0, ROW_HEIGHT));
        if editable {
            children.push(tree.action(
                "main.add_block",
                Role::Button,
                add_rect,
                "Add block",
                None,
                Target::AppendBlock,
            ));
        } else {
            let id = tree.node(
                "main.add_block",
                Role::Button,
                add_rect,
                Some("Add block"),
                None,
                Some("Page is read-only"),
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_read_only();
                node.set_disabled();
            }
            children.push(id);
        }
        tree.container("main", Role::Document, rect, Some("Page content"), children)
    }

    fn accessibility_encrypted_main(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let left = content.left()
            + if self.sidebar_open {
                SIDEBAR_WIDTH
            } else {
                0.0
            };
        let rect = Rect::from_min_max(
            Pos2::new(left, content.top() + TITLE_BAR_HEIGHT),
            content.max,
        );
        let column_left = left + 48.0;
        let column_width = (rect.width() - 96.0).clamp(200.0, 760.0);
        let projection = self.e2ee.editor.accessibility_projection(
            self.e2ee.unlocked(),
            self.e2ee.shared_access,
            self.encrypted_pages_verified(),
        );
        let mut children = Vec::new();
        let status_rect = Rect::from_min_size(
            Pos2::new(column_left, rect.top() + 24.0),
            egui::vec2(column_width, 24.0),
        );
        let status_id = tree.node(
            "main.status",
            Role::Status,
            status_rect,
            Some(&projection.status),
            None,
            Some("Encrypted save status"),
        );
        if let Some((_, node)) = tree
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == status_id)
        {
            node.set_live(Live::Polite);
        }
        children.push(status_id);
        let mut y = rect.top() + 64.0;
        if !projection.unlocked && !projection.shared_access {
            children.push(tree.node(
                "main.encrypted.locked",
                Role::Label,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 32.0)),
                Some(&crate::i18n::ui_text(
                    "Unlock this workspace to open encrypted pages.",
                )),
                None,
                None,
            ));
            y += 48.0;
            children.push(tree.action(
                "main.encrypted.open_settings",
                Role::Button,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(220.0, ROW_HEIGHT)),
                &crate::i18n::ui_text("Open encryption settings"),
                None,
                Target::OpenEncryptionSettings,
            ));
            y += ROW_HEIGHT + SPACE_8;
            if projection.job_active {
                let id = tree.node(
                    "main.encrypted.enable",
                    Role::Button,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(260.0, ROW_HEIGHT)),
                    Some(&crate::i18n::ui_text("Enable shared encrypted pages")),
                    None,
                    None,
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_disabled();
                }
                children.push(id);
            } else {
                children.push(tree.action(
                    "main.encrypted.enable",
                    Role::Button,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(260.0, ROW_HEIGHT)),
                    &crate::i18n::ui_text("Enable shared encrypted pages"),
                    None,
                    Target::EncryptedEnable,
                ));
            }
            return tree.container("main", Role::Document, rect, Some("Page content"), children);
        }
        if !projection.verified {
            children.push(tree.node(
                "main.encrypted.unverified",
                Role::Label,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 32.0)),
                Some(&crate::i18n::ui_text(
                    "Waiting for trusted device confirmation.",
                )),
                None,
                None,
            ));
            return tree.container("main", Role::Document, rect, Some("Page content"), children);
        }
        let mut x = column_left;
        if !projection.job_active {
            children.push(tree.action(
                "main.encrypted.refresh",
                Role::Button,
                Rect::from_min_size(Pos2::new(x, y), egui::vec2(180.0, ROW_HEIGHT)),
                &crate::i18n::ui_text("Refresh encrypted pages"),
                None,
                Target::EncryptedRefresh,
            ));
        } else {
            let id = tree.node(
                "main.encrypted.refresh",
                Role::Button,
                Rect::from_min_size(Pos2::new(x, y), egui::vec2(180.0, ROW_HEIGHT)),
                Some(&crate::i18n::ui_text("Refresh encrypted pages")),
                None,
                None,
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_disabled();
            }
            children.push(id);
        }
        x += 188.0;
        if projection.unlocked
            && !projection.dirty
            && !projection.job_active
            && !projection.page_list.is_empty()
        {
            children.push(tree.action(
                "main.encrypted.new_page",
                Role::Button,
                Rect::from_min_size(Pos2::new(x, y), egui::vec2(180.0, ROW_HEIGHT)),
                &crate::i18n::ui_text("New encrypted page"),
                None,
                Target::EncryptedNewPage,
            ));
        }
        y += ROW_HEIGHT + SPACE_16;
        if projection.page_list.is_empty() {
            children.push(tree.node(
                "main.encrypted.empty",
                Role::Label,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 24.0)),
                Some(&crate::i18n::ui_text("No encrypted pages yet")),
                None,
                None,
            ));
            y += 32.0;
        } else {
            children.push(tree.node(
                "main.encrypted.pages",
                Role::Heading,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 24.0)),
                Some("Encrypted pages"),
                None,
                None,
            ));
            y += 28.0;
            for (id, title) in &projection.page_list {
                let selected = projection
                    .selected
                    .as_ref()
                    .is_some_and(|page| &page.id == id);
                let key = format!("main.encrypted.page.{id}");
                let rect = Rect::from_min_size(
                    Pos2::new(column_left, y),
                    egui::vec2(column_width, ROW_HEIGHT),
                );
                let busy = projection.dirty || projection.job_active;
                let node_id = if busy {
                    tree.node(&key, Role::Button, rect, Some(title), None, None)
                } else {
                    tree.action(
                        &key,
                        Role::Button,
                        rect,
                        title,
                        None,
                        Target::EncryptedSelectPage(id.clone()),
                    )
                };
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == node_id)
                {
                    node.set_selected(selected);
                    if busy {
                        node.set_disabled();
                    }
                }
                children.push(node_id);
                y += ROW_HEIGHT + 4.0;
            }
            y += SPACE_8;
        }
        if let Some(page) = &projection.selected {
            if !page.editable {
                children.push(tree.node(
                    "main.encrypted.readonly",
                    Role::Label,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 24.0)),
                    Some(&crate::i18n::ui_text("Read-only encrypted access")),
                    None,
                    None,
                ));
                y += 32.0;
            }
            let title_rect =
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 44.0));
            let title_id = if page.editable {
                tree.action_with(
                    ActionSpec {
                        key: "main.encrypted.title",
                        role: Role::TextInput,
                        rect: title_rect,
                        label: &crate::i18n::ui_text("Encrypted page title"),
                        description: Some("Double tap to edit"),
                        target: Target::EncryptedTitle {
                            page_id: page.id.clone(),
                        },
                    },
                    &[Action::Click, Action::SetValue],
                )
            } else {
                tree.node(
                    "main.encrypted.title",
                    Role::Heading,
                    title_rect,
                    Some(&page.title),
                    None,
                    Some("Read-only encrypted page"),
                )
            };
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == title_id)
            {
                if page.editable {
                    node.set_value(page.title.as_str());
                } else {
                    node.set_read_only();
                    node.set_disabled();
                }
            }
            children.push(title_id);
            y += 56.0;
            for block in &page.blocks {
                let height = 40.0;
                let block_rect = Rect::from_min_size(
                    Pos2::new(column_left, y),
                    egui::vec2(column_width, height),
                );
                y += height + SPACE_8;
                if block.kind == crate::model::BlockKind::Divider {
                    children.push(tree.node(
                        &format!("main.encrypted.block.{}.{}", page.id, block.id),
                        Role::Label,
                        block_rect,
                        Some("Divider"),
                        None,
                        None,
                    ));
                    continue;
                }
                let label = format!("{} block", block.kind.label());
                let block_id = if block.editable {
                    tree.action_with(
                        ActionSpec {
                            key: &format!("main.encrypted.block.{}.{}", page.id, block.id),
                            role: Role::MultilineTextInput,
                            rect: block_rect,
                            label: &label,
                            description: Some("Double tap to edit"),
                            target: Target::EncryptedBlock {
                                page_id: page.id.clone(),
                                block_id: block.id.clone(),
                            },
                        },
                        &[Action::Click, Action::SetValue],
                    )
                } else {
                    tree.node(
                        &format!("main.encrypted.block.{}.{}", page.id, block.id),
                        Role::MultilineTextInput,
                        block_rect,
                        Some(&label),
                        Some(block.text.as_str()),
                        Some("Read-only encrypted block"),
                    )
                };
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == block_id)
                {
                    if block.editable {
                        node.set_value(block.text.as_str());
                    } else {
                        node.set_read_only();
                        node.set_disabled();
                    }
                }
                children.push(block_id);
            }
            if page.editable {
                children.push(tree.action(
                    "main.encrypted.add_block",
                    Role::Button,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(160.0, ROW_HEIGHT)),
                    &crate::i18n::ui_text("Add text block"),
                    None,
                    Target::EncryptedAddBlock {
                        page_id: page.id.clone(),
                    },
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
        }
        if !projection.issues.is_empty() {
            children.push(tree.node(
                "main.encrypted.issues",
                Role::Heading,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 24.0)),
                Some("Encrypted page issues"),
                None,
                None,
            ));
            y += 28.0;
            for issue in &projection.issues {
                children.push(tree.node(
                    &format!("main.encrypted.issue.{}", issue.page_id),
                    Role::Label,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 32.0)),
                    Some(&format!("{}: {}", issue.page_id, issue.message)),
                    None,
                    None,
                ));
                y += 36.0;
                if issue.state == crate::e2ee::sharing::EncryptedPageState::AwaitingEnrollment
                    && !projection.job_active
                {
                    children.push(tree.action(
                        &format!("main.encrypted.request_recovery.{}", issue.page_id),
                        Role::Button,
                        Rect::from_min_size(
                            Pos2::new(column_left, y),
                            egui::vec2(160.0, ROW_HEIGHT),
                        ),
                        &crate::i18n::ui_text("Request recovery"),
                        None,
                        Target::EncryptedEnable,
                    ));
                    y += ROW_HEIGHT + SPACE_8;
                }
            }
        }
        if let Some(page) = &projection.selected
            && page.access == crate::collab::Access::Full
            && !page.stale_devices.is_empty()
        {
            for (device_id, label) in &page.stale_devices {
                children.push(tree.action(
                    &format!("main.encrypted.recover.{device_id}"),
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left, y),
                        egui::vec2(column_width, ROW_HEIGHT),
                    ),
                    &format!("{}: {}", label, crate::i18n::ui_text("Recover device")),
                    None,
                    Target::EncryptedRecoverDevice {
                        page_id: page.id.clone(),
                        device_id: device_id.clone(),
                    },
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
        }
        if projection.conflict {
            children.push(tree.node(
                "main.encrypted.conflict",
                Role::Heading,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 28.0)),
                Some(&crate::i18n::ui_text("Resolve encrypted page conflict")),
                None,
                None,
            ));
            y += 36.0;
            children.push(tree.action(
                "main.encrypted.conflict_compare",
                Role::Button,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(180.0, ROW_HEIGHT)),
                &crate::i18n::ui_text("Compare versions"),
                None,
                Target::EncryptedConflictCompare,
            ));
            if projection.can_save_as_copy {
                children.push(tree.action(
                    "main.encrypted.conflict_save_new",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 188.0, y),
                        egui::vec2(200.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::ui_text("Save draft as new page"),
                    None,
                    Target::EncryptedConflictSaveNew,
                ));
            } else {
                let id = tree.node(
                    "main.encrypted.conflict_save_new",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 188.0, y),
                        egui::vec2(200.0, ROW_HEIGHT),
                    ),
                    Some(&crate::i18n::ui_text("Save draft as new page")),
                    None,
                    Some("Unlock this workspace to save a private copy"),
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_disabled();
                }
                children.push(id);
            }
            if projection.confirm_reload {
                let id = tree.node(
                    "main.encrypted.conflict_reload",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 396.0, y),
                        egui::vec2(200.0, ROW_HEIGHT),
                    ),
                    Some(&crate::i18n::ui_text("Reload remote version")),
                    None,
                    None,
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_disabled();
                }
                children.push(id);
            } else {
                children.push(tree.action(
                    "main.encrypted.conflict_reload",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 396.0, y),
                        egui::vec2(200.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::ui_text("Reload remote version"),
                    None,
                    Target::EncryptedConflictReload,
                ));
            }
            y += ROW_HEIGHT + SPACE_8;
            if projection.confirm_reload {
                children.push(tree.node(
                    "main.encrypted.conflict_reload_prompt",
                    Role::Label,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(column_width, 28.0)),
                    Some(&crate::i18n::ui_text(
                        "Discard local changes and load the remote version?",
                    )),
                    None,
                    None,
                ));
                y += 36.0;
                children.push(tree.action(
                    "main.encrypted.conflict_confirm_reload",
                    Role::Button,
                    Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(260.0, ROW_HEIGHT)),
                    &crate::i18n::ui_text("Confirm reload remote version"),
                    None,
                    Target::EncryptedConflictConfirmReload,
                ));
                children.push(tree.action(
                    "main.encrypted.conflict_cancel_reload",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(column_left + 268.0, y),
                        egui::vec2(120.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::ui_text("Cancel"),
                    None,
                    Target::EncryptedConflictCancelReload,
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
            if projection.conflict_compare
                && let Some(comparison) = &projection.conflict_comparison
            {
                for (key, label, title, blocks) in [
                    (
                        "local",
                        "Local draft",
                        &comparison.local_title,
                        &comparison.local_blocks,
                    ),
                    (
                        "remote",
                        "Remote version",
                        &comparison.remote_title,
                        &comparison.remote_blocks,
                    ),
                ] {
                    children.push(tree.node(
                        &format!("main.encrypted.conflict_preview.{key}.label"),
                        Role::Heading,
                        Rect::from_min_size(
                            Pos2::new(column_left, y),
                            egui::vec2(column_width, 28.0),
                        ),
                        Some(&crate::i18n::ui_text(label)),
                        None,
                        None,
                    ));
                    y += 32.0;
                    children.push(tree.node(
                        &format!("main.encrypted.conflict_preview.{key}.title"),
                        Role::Label,
                        Rect::from_min_size(
                            Pos2::new(column_left, y),
                            egui::vec2(column_width, 28.0),
                        ),
                        Some(title),
                        None,
                        Some(&crate::i18n::ui_text(label)),
                    ));
                    y += 32.0;
                    for (index, block) in blocks.iter().enumerate() {
                        if block.trim().is_empty() {
                            continue;
                        }
                        children.push(tree.node(
                            &format!("main.encrypted.conflict_preview.{key}.block.{index}"),
                            Role::Label,
                            Rect::from_min_size(
                                Pos2::new(column_left, y),
                                egui::vec2(column_width, 28.0),
                            ),
                            Some(block),
                            None,
                            Some(&crate::i18n::ui_text(label)),
                        ));
                        y += 32.0;
                    }
                }
                for (index, difference) in comparison.changed_blocks.iter().enumerate() {
                    let local = difference.local.as_deref().unwrap_or("");
                    let remote = difference.remote.as_deref().unwrap_or("");
                    children.push(tree.node(
                        &format!("main.encrypted.conflict_preview.diff.{index}"),
                        Role::Label,
                        Rect::from_min_size(
                            Pos2::new(column_left, y),
                            egui::vec2(column_width, 28.0),
                        ),
                        Some("Changed block"),
                        Some(&format!(
                            "{} -> {}",
                            if local.is_empty() { "absent" } else { local },
                            if remote.is_empty() { "absent" } else { remote }
                        )),
                        None,
                    ));
                    y += 32.0;
                }
            }
        }
        if projection.can_save {
            children.push(tree.action(
                "main.encrypted.save",
                Role::Button,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(180.0, ROW_HEIGHT)),
                &crate::i18n::ui_text("Save encrypted page"),
                None,
                Target::EncryptedSave,
            ));
        } else {
            let id = tree.node(
                "main.encrypted.save",
                Role::Button,
                Rect::from_min_size(Pos2::new(column_left, y), egui::vec2(180.0, ROW_HEIGHT)),
                Some(&crate::i18n::ui_text("Save encrypted page")),
                None,
                None,
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_disabled();
            }
            children.push(id);
        }
        tree.container("main", Role::Document, rect, Some("Page content"), children)
    }

    fn accessibility_first_run(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(
            content.center(),
            egui::vec2(content.width().min(460.0), content.height().min(360.0)),
        );
        let mut children = Vec::new();
        let mut y = rect.top() + 20.0;
        let title = crate::i18n::t("startup_welcome");
        let heading = match self.sign_in_step {
            SignInStep::Choice => title.clone(),
            SignInStep::Server => crate::i18n::t("startup_server_title"),
            SignInStep::Credentials => crate::i18n::t("startup_sign_in_title"),
        };
        children.push(tree.node(
            "first_run.title",
            Role::Heading,
            Rect::from_min_size(
                Pos2::new(rect.left() + 20.0, y),
                egui::vec2(rect.width() - 40.0, 32.0),
            ),
            Some(&heading),
            None,
            None,
        ));
        y += 44.0;
        let row_width = (rect.width() - 40.0).max(120.0);
        match self.sign_in_step {
            SignInStep::Choice => {
                for (key, label, choice) in [
                    (
                        "first_run.local",
                        crate::i18n::t("startup_local"),
                        InitialWorkspaceChoice::Local,
                    ),
                    (
                        "first_run.server",
                        crate::i18n::t("startup_server"),
                        InitialWorkspaceChoice::SelfHosted,
                    ),
                    (
                        "first_run.anonymous",
                        crate::i18n::t("startup_anonymous"),
                        InitialWorkspaceChoice::Anonymous,
                    ),
                ] {
                    children.push(tree.action(
                        key,
                        Role::Button,
                        Rect::from_min_size(
                            Pos2::new(rect.left() + 20.0, y),
                            egui::vec2(row_width, ROW_HEIGHT),
                        ),
                        &label,
                        None,
                        Target::ChooseInitialWorkspace(choice),
                    ));
                    y += ROW_HEIGHT + SPACE_8;
                }
                children.push(tree.node(
                    "first_run.description",
                    Role::Label,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 20.0, y),
                        egui::vec2(row_width, 44.0),
                    ),
                    Some(&crate::i18n::t("startup_temporary_description")),
                    None,
                    None,
                ));
                y += 52.0;
            }
            SignInStep::Server => {
                let url_id = tree.action_with(
                    ActionSpec {
                        key: "first_run.server_url",
                        role: Role::TextInput,
                        rect: Rect::from_min_size(
                            Pos2::new(rect.left() + 20.0, y),
                            egui::vec2(row_width, ROW_HEIGHT),
                        ),
                        label: "Server URL",
                        description: Some("Add comma-separated URLs for failover."),
                        target: Target::SetServerUrl,
                    },
                    &[Action::SetValue],
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == url_id)
                {
                    node.set_value(self.server.url.as_str());
                }
                children.push(url_id);
                y += ROW_HEIGHT + SPACE_16;
                children.push(tree.action(
                    "first_run.server_back",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 20.0, y),
                        egui::vec2(110.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::t("startup_back"),
                    None,
                    Target::ServerAction(ServerCommand::BackToSignInChoice),
                ));
                children.push(tree.action(
                    "first_run.server_continue",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 140.0, y),
                        egui::vec2(120.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::t("startup_continue"),
                    None,
                    Target::ServerAction(ServerCommand::ConfirmServerAddress),
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
            SignInStep::Credentials => {
                let email_id = tree.action_with(
                    ActionSpec {
                        key: "first_run.email",
                        role: Role::TextInput,
                        rect: Rect::from_min_size(
                            Pos2::new(rect.left() + 20.0, y),
                            egui::vec2(row_width, ROW_HEIGHT),
                        ),
                        label: "Email",
                        description: None,
                        target: Target::SetServerEmail,
                    },
                    &[Action::SetValue],
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == email_id)
                {
                    node.set_value(self.server.email.as_str());
                }
                children.push(email_id);
                y += ROW_HEIGHT + SPACE_8;
                children.push(tree.node(
                    "first_run.password",
                    Role::Label,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 20.0, y),
                        egui::vec2(row_width, ROW_HEIGHT),
                    ),
                    Some("Password"),
                    None,
                    Some("Password field"),
                ));
                y += ROW_HEIGHT + SPACE_16;
                children.push(tree.action(
                    "first_run.signin_back",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 20.0, y),
                        egui::vec2(110.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::t("startup_back"),
                    None,
                    Target::ServerAction(ServerCommand::BackToServerAddress),
                ));
                children.push(tree.action(
                    "first_run.signin_connect",
                    Role::Button,
                    Rect::from_min_size(
                        Pos2::new(rect.left() + 140.0, y),
                        egui::vec2(120.0, ROW_HEIGHT),
                    ),
                    &crate::i18n::ui_text("Connect"),
                    None,
                    Target::ServerAction(ServerCommand::ConnectServer),
                ));
                y += ROW_HEIGHT + SPACE_8;
            }
        }
        if let Some(status) = &self.server.status {
            let text = status.label();
            children.push(tree.node(
                "first_run.status",
                Role::Status,
                Rect::from_min_size(
                    Pos2::new(rect.left() + 20.0, y),
                    egui::vec2(row_width, 24.0),
                ),
                Some(&text),
                None,
                None,
            ));
        }
        tree.container("first_run", Role::Dialog, rect, Some(&title), children)
    }

    fn accessibility_onboarding(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(content.center(), egui::vec2(460.0, 420.0));
        let mut children = Vec::new();
        let mut y = rect.top() + 20.0;
        let width = (rect.width() - 40.0).max(120.0);
        children.push(tree.node(
            "onboarding.title",
            Role::Heading,
            Rect::from_min_size(Pos2::new(rect.left() + 20.0, y), egui::vec2(width, 32.0)),
            Some(&crate::i18n::t("onboarding_title")),
            None,
            None,
        ));
        y += 40.0;
        for (key, title, description, choice) in [
            (
                "onboarding.work",
                crate::i18n::t("onboarding_work"),
                crate::i18n::t("onboarding_work_desc"),
                "work",
            ),
            (
                "onboarding.personal",
                crate::i18n::t("onboarding_personal"),
                crate::i18n::t("onboarding_personal_desc"),
                "personal",
            ),
            (
                "onboarding.school",
                crate::i18n::t("onboarding_school"),
                crate::i18n::t("onboarding_school_desc"),
                "school",
            ),
        ] {
            children.push(tree.action(
                key,
                Role::Button,
                Rect::from_min_size(Pos2::new(rect.left() + 20.0, y), egui::vec2(width, 52.0)),
                &title,
                Some(&description),
                Target::CompleteOnboarding(choice.to_string()),
            ));
            y += 60.0;
        }
        children.push(tree.action(
            "onboarding.skip",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.left() + 20.0, y),
                egui::vec2(width, ROW_HEIGHT),
            ),
            &crate::i18n::t("skip_for_now"),
            None,
            Target::CloseOnboarding,
        ));
        children.push(tree.action(
            "onboarding.close",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - 48.0, rect.top() + 16.0),
                egui::vec2(28.0, 28.0),
            ),
            "Close onboarding",
            None,
            Target::CloseOnboarding,
        ));
        tree.container(
            "onboarding",
            Role::Dialog,
            rect,
            Some(&crate::i18n::t("onboarding_title")),
            children,
        )
    }

    fn accessibility_settings(&self, tree: &mut TreeBuilder, content: Rect) -> Option<NodeId> {
        let width = (content.width() - 2.0 * DIALOG_INSET).clamp(320.0, SETTINGS_MAX_WIDTH);
        let height = (content.height() - 2.0 * DIALOG_INSET).clamp(280.0, SETTINGS_MAX_HEIGHT);
        let rect = Rect::from_center_size(content.center(), egui::vec2(width, height));
        let mut children = Vec::new();
        let title_rect = Rect::from_min_size(
            Pos2::new(
                rect.left() + SETTINGS_CONTENT_PADDING,
                rect.top() + SPACE_16,
            ),
            egui::vec2(width - 2.0 * SETTINGS_CONTENT_PADDING, 32.0),
        );
        children.push(tree.node(
            "settings.title",
            Role::Heading,
            title_rect,
            Some("Settings"),
            None,
            None,
        ));
        let close_size = 28.0;
        children.push(tree.action(
            "settings.close",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - SPACE_16 - close_size, rect.top() + SPACE_16),
                egui::vec2(close_size, close_size),
            ),
            "Close settings",
            None,
            Target::CloseSettings,
        ));
        let search_rect = Rect::from_min_size(
            Pos2::new(rect.left() + SETTINGS_CONTENT_PADDING, rect.top() + 56.0),
            egui::vec2(SETTINGS_RAIL_WIDTH - 2.0 * SPACE_8, ROW_HEIGHT),
        );
        let search_id = tree.action_with(
            ActionSpec {
                key: "settings.search",
                role: Role::TextInput,
                rect: search_rect,
                label: "Search settings",
                description: None,
                target: Target::SetSettingsQuery,
            },
            &[Action::SetValue],
        );
        if let Some((_, node)) = tree
            .nodes
            .iter_mut()
            .find(|(candidate, _)| *candidate == search_id)
        {
            node.set_value(self.settings.query.as_str());
        }
        children.push(search_id);
        let mut y = rect.top() + 56.0 + ROW_HEIGHT + SPACE_16;
        let nav_x = rect.left() + SETTINGS_CONTENT_PADDING;
        let nav_width = SETTINGS_RAIL_WIDTH - 2.0 * SPACE_8;
        for (section, pages) in SETTINGS_NAV {
            let section_id = tree.node(
                &format!("settings.section.{section}"),
                Role::Heading,
                Rect::from_min_size(Pos2::new(nav_x, y), egui::vec2(nav_width, 24.0)),
                Some(section),
                None,
                None,
            );
            children.push(section_id);
            y += 24.0 + SPACE_8;
            for (page, _) in *pages {
                let label = crate::i18n::ui_text(page);
                let id = tree.action(
                    &format!("settings.nav.{page}"),
                    Role::Tab,
                    Rect::from_min_size(Pos2::new(nav_x, y), egui::vec2(nav_width, ROW_HEIGHT)),
                    &label,
                    None,
                    Target::SetSettingsPage((*page).to_string()),
                );
                if let Some((_, node)) = tree
                    .nodes
                    .iter_mut()
                    .find(|(candidate, _)| *candidate == id)
                {
                    node.set_selected(self.settings.page == *page);
                }
                children.push(id);
                y += ROW_HEIGHT + 4.0;
            }
            y += SPACE_8;
        }
        let pane_x = rect.left() + SETTINGS_RAIL_WIDTH + SETTINGS_CONTENT_PADDING;
        let pane_width = (rect.right() - SETTINGS_CONTENT_PADDING - pane_x).max(160.0);
        let mut pane_y = rect.top() + 56.0;
        let page_label = crate::i18n::ui_text(&self.settings.page);
        children.push(tree.node(
            "settings.page_title",
            Role::Heading,
            Rect::from_min_size(Pos2::new(pane_x, pane_y), egui::vec2(pane_width, 32.0)),
            Some(&page_label),
            None,
            None,
        ));
        pane_y += 40.0;
        let rows = super::settings_search::visible_rows(&self.settings.page, &self.settings.query);
        if rows.is_empty() {
            let message = if self.settings.page == "Server" {
                format!("Server address: {}", self.server.url)
            } else if self.settings.query.trim().is_empty() {
                format!("{page_label} settings")
            } else {
                "No settings match this search".to_string()
            };
            children.push(tree.node(
                "settings.empty",
                Role::Label,
                Rect::from_min_size(Pos2::new(pane_x, pane_y), egui::vec2(pane_width, 24.0)),
                Some(&message),
                None,
                None,
            ));
            pane_y += 32.0;
        }
        let mut last_section = "";
        for row in rows {
            if row.section != last_section {
                last_section = row.section;
                children.push(tree.node(
                    &format!("settings.row_section.{}", row.section),
                    Role::Heading,
                    Rect::from_min_size(Pos2::new(pane_x, pane_y), egui::vec2(pane_width, 24.0)),
                    Some(&crate::i18n::ui_text(row.section)),
                    None,
                    None,
                ));
                pane_y += 28.0;
            }
            let title = crate::i18n::ui_text(row.title);
            let description = crate::i18n::ui_text(row.description);
            children.push(tree.node(
                &format!("settings.row.{}", row.id),
                Role::Label,
                Rect::from_min_size(Pos2::new(pane_x, pane_y), egui::vec2(pane_width, 44.0)),
                Some(&title),
                None,
                Some(&description),
            ));
            pane_y += 48.0;
            if pane_y > rect.bottom() - 48.0 {
                break;
            }
        }
        if let Some(status) = &self.settings.status {
            let id = tree.node(
                "settings.status",
                Role::Status,
                Rect::from_min_size(
                    Pos2::new(pane_x, rect.bottom() - 40.0),
                    egui::vec2(pane_width, 24.0),
                ),
                Some(status),
                None,
                None,
            );
            if let Some((_, node)) = tree
                .nodes
                .iter_mut()
                .find(|(candidate, _)| *candidate == id)
            {
                node.set_live(Live::Polite);
            }
            children.push(id);
        }
        Some(tree.container("settings", Role::Dialog, rect, Some("Settings"), children))
    }

    fn accessibility_library(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(content.center(), content.size() * 0.8);
        let mut children = Vec::new();
        children.push(tree.node(
            "library.title",
            Role::Heading,
            Rect::from_min_size(rect.min + egui::vec2(24.0, 16.0), egui::vec2(240.0, 32.0)),
            Some("Library"),
            None,
            None,
        ));
        children.push(tree.action(
            "library.close",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - 48.0, rect.top() + 16.0),
                egui::vec2(28.0, 28.0),
            ),
            "Close library",
            None,
            Target::CloseLibrary,
        ));
        let mut y = rect.top() + 64.0;
        for page in self
            .workspace
            .pages
            .iter()
            .filter(|page| !page.trashed && !page.archived)
        {
            children.push(tree.action(
                &format!("library.page.{}", page.id),
                Role::Link,
                Rect::from_min_size(
                    Pos2::new(rect.left() + 24.0, y),
                    egui::vec2((rect.width() - 48.0).max(120.0), ROW_HEIGHT),
                ),
                &page.title,
                Some("Open page"),
                Target::SelectPage(page.id.clone()),
            ));
            y += ROW_HEIGHT + SPACE_8;
            if y > rect.bottom() - 32.0 {
                break;
            }
        }
        tree.container("library", Role::Dialog, rect, Some("Library"), children)
    }

    fn accessibility_share(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        self.accessibility_simple_dialog(
            tree,
            content,
            "share",
            "Share",
            "Close share",
            Target::CloseShare,
        )
    }

    fn accessibility_search(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(
            content.center(),
            egui::vec2(content.width().min(720.0), content.height().min(560.0)),
        );
        let children = vec![
            tree.node(
                "search.title",
                Role::Heading,
                Rect::from_min_size(rect.min + egui::vec2(24.0, 16.0), egui::vec2(240.0, 32.0)),
                Some("Search"),
                None,
                None,
            ),
            tree.action(
                "search.close",
                Role::Button,
                Rect::from_min_size(
                    Pos2::new(rect.right() - 48.0, rect.top() + 16.0),
                    egui::vec2(28.0, 28.0),
                ),
                "Close search",
                None,
                Target::CloseSearch,
            ),
        ];
        tree.container("search", Role::Dialog, rect, Some("Search"), children)
    }

    fn accessibility_page_actions(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(content.center(), egui::vec2(360.0, 420.0));
        let mut children = Vec::new();
        children.push(tree.node(
            "page_actions.title",
            Role::Heading,
            Rect::from_min_size(rect.min + egui::vec2(16.0, 16.0), egui::vec2(240.0, 28.0)),
            Some("Page actions"),
            None,
            None,
        ));
        children.push(tree.action(
            "page_actions.close",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - 44.0, rect.top() + 16.0),
                egui::vec2(28.0, 28.0),
            ),
            "Close page actions",
            None,
            Target::ClosePageActions,
        ));
        let mut y = rect.top() + 56.0;
        for (key, label, target) in [
            (
                "page_actions.version_history",
                "Version history",
                Target::OpenVersionHistory,
            ),
            (
                "page_actions.copy_contents",
                "Copy page contents",
                Target::CopyPageContents,
            ),
            ("page_actions.share", "Share", Target::OpenShare),
        ] {
            children.push(tree.action(
                key,
                Role::Button,
                Rect::from_min_size(
                    Pos2::new(rect.left() + 16.0, y),
                    egui::vec2((rect.width() - 32.0).max(120.0), ROW_HEIGHT),
                ),
                label,
                None,
                target,
            ));
            y += ROW_HEIGHT + SPACE_8;
        }
        tree.container(
            "page_actions",
            Role::Dialog,
            rect,
            Some("Page actions"),
            children,
        )
    }

    fn accessibility_version_history(&self, tree: &mut TreeBuilder, content: Rect) -> NodeId {
        let rect = Rect::from_center_size(content.center(), egui::vec2(440.0, 380.0));
        let mut children = Vec::new();
        children.push(tree.node(
            "version_history.title",
            Role::Heading,
            Rect::from_min_size(rect.min + egui::vec2(16.0, 16.0), egui::vec2(260.0, 28.0)),
            Some("Version history"),
            None,
            None,
        ));
        children.push(tree.action(
            "version_history.close",
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - 44.0, rect.top() + 16.0),
                egui::vec2(28.0, 28.0),
            ),
            "Close version history",
            None,
            Target::CloseVersionHistory,
        ));
        let mut y = rect.top() + 56.0;
        for version in self.versions.iter().take(6) {
            children.push(tree.node(
                &format!("version_history.item.{}", version.version),
                Role::Label,
                Rect::from_min_size(
                    Pos2::new(rect.left() + 16.0, y),
                    egui::vec2((rect.width() - 32.0).max(120.0), ROW_HEIGHT),
                ),
                Some(&format!("Version {} · {}", version.version, version.title)),
                None,
                Some(&version.updated_at),
            ));
            y += ROW_HEIGHT + SPACE_8;
        }
        tree.container(
            "version_history",
            Role::Dialog,
            rect,
            Some("Version history"),
            children,
        )
    }

    fn accessibility_simple_dialog(
        &self,
        tree: &mut TreeBuilder,
        content: Rect,
        key: &str,
        title: &str,
        close_label: &str,
        close_target: Target,
    ) -> NodeId {
        let rect = Rect::from_center_size(content.center(), egui::vec2(440.0, 320.0));
        let mut children = Vec::new();
        children.push(tree.node(
            &format!("{key}.title"),
            Role::Heading,
            Rect::from_min_size(rect.min + egui::vec2(16.0, 16.0), egui::vec2(280.0, 28.0)),
            Some(title),
            None,
            None,
        ));
        children.push(tree.action(
            &format!("{key}.close"),
            Role::Button,
            Rect::from_min_size(
                Pos2::new(rect.right() - 44.0, rect.top() + 16.0),
                egui::vec2(28.0, 28.0),
            ),
            close_label,
            None,
            close_target,
        ));
        tree.container(key, Role::Dialog, rect, Some(title), children)
    }
}

fn page_contains_block(blocks: &[crate::model::Block], id: &str) -> bool {
    blocks
        .iter()
        .any(|block| block.id == id || page_contains_block(&block.children, id))
}

fn collect_blocks<'a>(
    blocks: &'a [crate::model::Block],
    depth: u8,
    out: &mut Vec<(&'a crate::model::Block, u8)>,
) {
    for block in blocks {
        out.push((block, depth));
        collect_blocks(&block.children, depth.saturating_add(1), out);
    }
}
