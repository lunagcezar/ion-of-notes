//! Accessibility tree and Android TalkBack bridge tests (spec 0680).

mod common;

use egui::Rect;
use egui::accesskit::{Action, ActionData, ActionRequest, NodeId, Role, TreeId, TreeUpdate};
use ion_of_notes::client::Client;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::ui::IonOfNotesApp;

const CONTENT: Rect = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1320.0, 900.0));

fn test_app() -> (egui::Context, IonOfNotesApp) {
    let mut workspace = Workspace::seed("Accessibility sample");
    workspace.settings.landing_page = Some("p-home".into());
    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(workspace.clone()),
    )));
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let app = IonOfNotesApp::with_client(&creation, None, client, workspace);
    (ctx, app)
}

fn tree(app: &IonOfNotesApp) -> TreeUpdate {
    app.accessibility_tree(CONTENT, 1.0)
}

fn find_label<'a>(
    tree: &'a TreeUpdate,
    role: Role,
    label: &str,
) -> &'a (NodeId, egui::accesskit::Node) {
    tree.nodes
        .iter()
        .find(|(_, node)| node.role() == role && node.label() == Some(label))
        .unwrap_or_else(|| panic!("missing {role:?} node labeled {label:?}"))
}

fn find_value(tree: &TreeUpdate, role: Role, value: &str) -> NodeId {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.role() == role && node.value().is_some_and(|text| text.contains(value))
        })
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("missing {role:?} node containing {value:?}"))
}

fn click(id: NodeId) -> ActionRequest {
    ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: None,
    }
}

fn set_value(id: NodeId, value: &str) -> ActionRequest {
    ActionRequest {
        action: Action::SetValue,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: Some(ActionData::Value(value.into())),
    }
}

fn assert_interactive_nodes_named(tree: &TreeUpdate) {
    for (id, node) in &tree.nodes {
        let interactive = node.supports_action(Action::Click)
            || node.supports_action(Action::SetValue)
            || node.supports_action(Action::Focus);
        if interactive {
            let named = node.label().is_some_and(|label| !label.trim().is_empty())
                || node.value().is_some_and(|value| !value.trim().is_empty())
                || node
                    .description()
                    .is_some_and(|description| !description.trim().is_empty());
            assert!(
                named,
                "interactive accessibility node {id:?} is unnamed: {node:?}"
            );
        }
        if let Some(bounds) = node.bounds() {
            assert!(
                bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0,
                "node {id:?} has empty bounds: {bounds:?}"
            );
        }
    }
}

#[test]
fn accessibility_tree_exposes_page_sidebar_blocks_buttons_and_status() {
    let (_ctx, app) = test_app();
    let tree = tree(&app);
    assert_interactive_nodes_named(&tree);
    assert_eq!(
        tree.tree.as_ref().map(|info| info.root),
        Some(find_label(&tree, Role::Window, "Accessibility sample").0)
    );
    find_label(&tree, Role::Heading, "Home");
    find_label(&tree, Role::Link, "Getting Started");
    find_label(&tree, Role::Link, "Projects");
    find_label(&tree, Role::Link, "Tasks");
    find_label(&tree, Role::Button, "Settings");
    find_label(&tree, Role::Button, "Share");
    find_label(&tree, Role::Button, "Menu");
    find_label(&tree, Role::Button, "Search or ask");
    find_label(&tree, Role::Button, "Page actions");
    find_label(&tree, Role::Status, "All changes saved");
    let block = find_value(
        &tree,
        Role::MultilineTextInput,
        "Pages are grouped into a simple tree.",
    );
    let block_node = &tree.nodes.iter().find(|(id, _)| *id == block).unwrap().1;
    assert!(block_node.supports_action(Action::Click));
    assert!(block_node.supports_action(Action::SetValue));
    find_value(&tree, Role::MultilineTextInput, "Documentation");
}

#[test]
fn accessibility_actions_select_pages_and_edit_blocks() {
    let (ctx, mut app) = test_app();
    let tree_update = tree(&app);
    let getting_started = find_label(&tree_update, Role::Link, "Getting Started").0;
    assert!(app.apply_accessibility_action(&click(getting_started), CONTENT, 1.0, &ctx));
    let tree_update = tree(&app);
    find_label(&tree_update, Role::Heading, "Getting Started");
    find_value(&tree_update, Role::MultilineTextInput, "Things to try");

    let todo = find_label(&tree_update, Role::CheckBox, "Rename this page").0;
    assert!(app.apply_accessibility_action(&click(todo), CONTENT, 1.0, &ctx));
    let toggled = tree(&app);
    let todo_node = &toggled
        .nodes
        .iter()
        .find(|(id, _)| *id == todo)
        .expect("todo block")
        .1;
    assert_eq!(todo_node.toggled(), Some(egui::accesskit::Toggled::True));

    let block = find_value(&tree_update, Role::MultilineTextInput, "Things to try");
    assert!(app.apply_accessibility_action(&click(block), CONTENT, 1.0, &ctx));
    let focused = tree(&app);
    let focused_block = &focused
        .nodes
        .iter()
        .find(|(id, _)| *id == block)
        .expect("focused block")
        .1;
    assert!(focused_block.supports_action(Action::SetValue));
    assert!(app.apply_accessibility_action(
        &set_value(block, "Things to try accessibly"),
        CONTENT,
        1.0,
        &ctx
    ));
    let updated = tree(&app);
    find_value(
        &updated,
        Role::MultilineTextInput,
        "Things to try accessibly",
    );
}

#[test]
fn accessibility_settings_dialog_has_named_navigation_rows_and_close() {
    let (ctx, mut app) = test_app();
    let tree_update = tree(&app);
    let settings = find_label(&tree_update, Role::Button, "Settings").0;
    assert!(app.apply_accessibility_action(&click(settings), CONTENT, 1.0, &ctx));
    let opened = tree(&app);
    assert_interactive_nodes_named(&opened);
    let dialog = find_label(&opened, Role::Dialog, "Settings").0;
    assert_eq!(
        opened.tree.as_ref().map(|info| info.root),
        Some(find_label(&opened, Role::Window, "Accessibility sample").0)
    );
    assert!(
        opened
            .nodes
            .iter()
            .any(|(id, node)| *id == dialog && node.role() == Role::Dialog)
    );
    find_label(
        &opened,
        Role::Tab,
        &ion_of_notes::i18n::ui_text("Preferences"),
    );
    find_label(&opened, Role::Tab, &ion_of_notes::i18n::ui_text("Server"));
    let general = find_label(&opened, Role::Tab, &ion_of_notes::i18n::ui_text("General")).0;
    assert!(app.apply_accessibility_action(&click(general), CONTENT, 1.0, &ctx));
    let general_tree = tree(&app);
    find_label(
        &general_tree,
        Role::Heading,
        &ion_of_notes::i18n::ui_text("Workspace identity"),
    );
    let workspace_name = find_label(
        &general_tree,
        Role::Label,
        &ion_of_notes::i18n::ui_text("Workspace name"),
    );
    // AccessKit's Role::Label surfaces its value as the Android content
    // description, so static labels must also carry the title as value.
    assert_eq!(
        workspace_name.1.value(),
        Some(ion_of_notes::i18n::ui_text("Workspace name").as_str())
    );
    let close = find_label(&general_tree, Role::Button, "Close settings").0;
    assert!(app.apply_accessibility_action(&click(close), CONTENT, 1.0, &ctx));
    let closed = tree(&app);
    assert!(
        !closed
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Dialog && node.label() == Some("Settings"))
    );
}

#[test]
fn accessibility_share_and_search_overlays_are_named_and_closable() {
    let (ctx, mut app) = test_app();
    let tree_update = tree(&app);
    let share = find_label(&tree_update, Role::Button, "Share").0;
    assert!(app.apply_accessibility_action(&click(share), CONTENT, 1.0, &ctx));
    let opened = tree(&app);
    assert_interactive_nodes_named(&opened);
    find_label(&opened, Role::Dialog, "Share");
    let close = find_label(&opened, Role::Button, "Close share").0;
    assert!(app.apply_accessibility_action(&click(close), CONTENT, 1.0, &ctx));
    let tree_update = tree(&app);
    let search = find_label(&tree_update, Role::Button, "Search or ask").0;
    assert!(app.apply_accessibility_action(&click(search), CONTENT, 1.0, &ctx));
    let opened = tree(&app);
    assert_interactive_nodes_named(&opened);
    find_label(&opened, Role::Dialog, "Search");
    let close = find_label(&opened, Role::Button, "Close search").0;
    assert!(app.apply_accessibility_action(&click(close), CONTENT, 1.0, &ctx));
    assert!(
        !tree(&app)
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Dialog && node.label() == Some("Search"))
    );
}

#[test]
fn accessibility_focus_order_starts_with_dialog_then_chrome_and_page() {
    let (_ctx, app) = test_app();
    let tree_update = tree(&app);
    let root = find_label(&tree_update, Role::Window, "Accessibility sample").0;
    let root_node = &tree_update
        .nodes
        .iter()
        .find(|(id, _)| *id == root)
        .unwrap()
        .1;
    let children = root_node.children();
    assert_eq!(children.len(), 3, "top bar, sidebar and main content");
    let role = |id: NodeId| {
        tree_update
            .nodes
            .iter()
            .find(|(candidate, _)| *candidate == id)
            .map(|(_, node)| node.role())
            .unwrap()
    };
    assert_eq!(role(children[0]), Role::Toolbar);
    assert_eq!(role(children[1]), Role::Pane);
    assert_eq!(role(children[2]), Role::Document);
}

#[test]
fn accessibility_rejects_edits_on_locked_pages_and_announces_read_only() {
    let mut workspace = Workspace::seed("Locked accessibility");
    workspace.settings.landing_page = Some("p-home".into());
    let page = workspace.page_mut("p-home").unwrap();
    page.locked = true;
    page.blocks.push(ion_of_notes::model::Block::new(
        "todo-locked",
        ion_of_notes::model::BlockKind::Todo,
        "Locked task",
    ));
    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(workspace.clone()),
    )));
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = IonOfNotesApp::with_client(&creation, None, client, workspace);
    let tree_update = tree(&app);
    let block_id = find_value(
        &tree_update,
        Role::MultilineTextInput,
        "Pages are grouped into a simple tree.",
    );
    let block = &tree_update
        .nodes
        .iter()
        .find(|(id, _)| *id == block_id)
        .unwrap()
        .1;
    assert!(!block.supports_action(Action::Click));
    assert!(!block.supports_action(Action::SetValue));
    assert!(block.is_read_only());
    assert!(!app.apply_accessibility_action(&click(block_id), CONTENT, 1.0, &ctx));
    assert!(!app.apply_accessibility_action(
        &set_value(block_id, "changed while locked"),
        CONTENT,
        1.0,
        &ctx
    ));
    let after = tree(&app);
    let unchanged = &after
        .nodes
        .iter()
        .find(|(id, _)| *id == block_id)
        .unwrap()
        .1;
    assert!(
        unchanged
            .value()
            .is_some_and(|value| value.contains("Pages are grouped"))
    );
    let todo = find_label(&tree_update, Role::CheckBox, "Locked task").0;
    assert!(!app.apply_accessibility_action(&click(todo), CONTENT, 1.0, &ctx));
    let todo_after = tree(&app);
    let todo_after = &todo_after
        .nodes
        .iter()
        .find(|(id, _)| *id == todo)
        .unwrap()
        .1;
    assert!(
        !todo_after
            .toggled()
            .is_some_and(|value| value == egui::accesskit::Toggled::True)
    );
}

#[test]
fn accessibility_onboarding_and_first_run_dialogs_are_named_and_actionable() {
    let (ctx, _app) = test_app();
    let workspace = Workspace::default();
    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(workspace.clone()),
    )));
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut onboarding = IonOfNotesApp::with_client(&creation, None, client, workspace);
    let tree_update = tree(&onboarding);
    assert_interactive_nodes_named(&tree_update);
    find_label(
        &tree_update,
        Role::Dialog,
        &ion_of_notes::i18n::t("onboarding_title"),
    );
    let work = find_label(
        &tree_update,
        Role::Button,
        &ion_of_notes::i18n::t("onboarding_work"),
    )
    .0;
    assert!(onboarding.apply_accessibility_action(&click(work), CONTENT, 1.0, &ctx));
    assert!(
        !tree(&onboarding)
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Dialog
                && node.label() == Some(ion_of_notes::i18n::t("onboarding_title").as_str()))
    );

    let profile = common::temp_dir("accessibility-first-run");
    let session = ion_of_notes::app::desktop_session::DesktopSession::new(
        profile.join("workspace.json"),
        profile.join("collab.json"),
    );
    let mut first_run = IonOfNotesApp::with_desktop_session(&creation, None, session);
    let tree_update = tree(&first_run);
    assert_interactive_nodes_named(&tree_update);
    find_label(
        &tree_update,
        Role::Dialog,
        &ion_of_notes::i18n::t("startup_welcome"),
    );
    let local = find_label(
        &tree_update,
        Role::Button,
        &ion_of_notes::i18n::t("startup_local"),
    )
    .0;
    assert!(first_run.apply_accessibility_action(&click(local), CONTENT, 1.0, &ctx));
    assert!(
        !tree(&first_run)
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Dialog
                && node.label() == Some(ion_of_notes::i18n::t("startup_welcome").as_str()))
    );
    let _ = std::fs::remove_dir_all(profile);
}

#[test]
fn accessibility_represents_encrypted_editor_projection_and_actions() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::model::{
        Block, BlockKind, EncryptedE2eePageInput, Page, RichText, derive_page_key,
        encrypt_page_content,
    };
    use std::sync::Arc;

    let mut workspace = Workspace::default();
    workspace.settings.id = "accessibility-e2ee".into();
    workspace.settings.onboarding_completed = true;
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let setup = initialize_e2ee_workspace(
        &mut client,
        "accessibility-e2ee",
        "m-owner",
        credentials.as_ref(),
    )
    .unwrap();
    let mut page = Page::new("encrypted-page", "Encrypted initial title", "");
    let mut formatted = Block::new("formatted-block", BlockKind::Paragraph, "Bold text");
    let mut bold = RichText::text("Bold ");
    bold.annotations_mut().bold = true;
    formatted.rich_text = vec![bold, RichText::text("text")];
    formatted.text = "Bold text".into();
    page.blocks = vec![
        Block::new(
            "encrypted-block",
            BlockKind::Paragraph,
            "Encrypted body text",
        ),
        formatted,
    ];
    let page_key =
        derive_page_key(&setup.content_key, "accessibility-e2ee", "encrypted-page").unwrap();
    client
        .put_e2ee_page_v2(
            "encrypted-page",
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &page_key, "accessibility-e2ee").unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let mut locked_page = Page::new("locked-encrypted", "Locked encrypted page", "");
    locked_page.locked = true;
    locked_page.blocks = vec![Block::new(
        "locked-encrypted-block",
        BlockKind::Paragraph,
        "Locked encrypted body",
    )];
    let locked_key =
        derive_page_key(&setup.content_key, "accessibility-e2ee", "locked-encrypted").unwrap();
    client
        .put_e2ee_page_v2(
            "locked-encrypted",
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&locked_page, &locked_key, "accessibility-e2ee")
                    .unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let workspace = client.workspace().unwrap();
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = IonOfNotesApp::with_client(&creation, None, client, workspace);
    app.set_e2ee_credential_store(credentials);
    for _ in 0..10 {
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1320.0, 900.0),
                )),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
    }
    let tree_update = tree(&app);
    assert_interactive_nodes_named(&tree_update);
    find_label(&tree_update, Role::Status, "All encrypted changes saved");
    find_value(&tree_update, Role::TextInput, "Encrypted initial title");
    let block_id = find_value(
        &tree_update,
        Role::MultilineTextInput,
        "Encrypted body text",
    );
    assert!(app.apply_accessibility_action(
        &set_value(block_id, "Encrypted updated body"),
        CONTENT,
        1.0,
        &ctx
    ));
    let updated = tree(&app);
    find_value(&updated, Role::MultilineTextInput, "Encrypted updated body");
    assert!(
        updated.nodes.iter().any(|(_, node)| {
            node.role() == Role::Status
                && node
                    .label()
                    .is_some_and(|label| label.contains("Unsaved encrypted changes"))
        }),
        "encrypted dirty status must be exposed"
    );
    let formatted = find_value(&updated, Role::MultilineTextInput, "Bold text");
    let formatted_node = &updated
        .nodes
        .iter()
        .find(|(id, _)| *id == formatted)
        .unwrap()
        .1;
    assert!(
        formatted_node.is_read_only(),
        "formatted rich text must remain read-only"
    );
    assert!(!formatted_node.supports_action(Action::SetValue));
    assert!(
        !app.apply_accessibility_action(
            &set_value(formatted, "Changed rich text"),
            CONTENT,
            1.0,
            &ctx
        ),
        "accessibility must not replace formatted rich text"
    );
    find_value(&tree(&app), Role::MultilineTextInput, "Bold text");
    let save = find_label(&updated, Role::Button, "Save encrypted page").0;
    let (locked_tab, locked_tab_node) = find_label(&updated, Role::Button, "Locked encrypted page");
    assert!(locked_tab_node.is_disabled());
    assert!(!app.apply_accessibility_action(&click(*locked_tab), CONTENT, 1.0, &ctx));
    assert!(app.apply_accessibility_action(&click(save), CONTENT, 1.0, &ctx));
    assert!(app.apply_accessibility_action(&click(*locked_tab), CONTENT, 1.0, &ctx));
    let locked_tree = tree(&app);
    find_label(&locked_tree, Role::Label, "Read-only encrypted access");
    let locked_block = find_value(
        &locked_tree,
        Role::MultilineTextInput,
        "Locked encrypted body",
    );
    let locked_node = &locked_tree
        .nodes
        .iter()
        .find(|(id, _)| *id == locked_block)
        .unwrap()
        .1;
    assert!(locked_node.is_read_only());
    assert!(!locked_node.supports_action(Action::SetValue));
    assert!(!app.apply_accessibility_action(
        &set_value(locked_block, "should not change"),
        CONTENT,
        1.0,
        &ctx
    ));
}

#[test]
fn accessibility_conflict_flow_compares_and_confirms_remote_resolution() {
    let (ctx, mut app) = test_app();
    let mut base = app.active_workspace().clone();
    let initial = tree(&app);
    let getting_started = find_label(&initial, Role::Link, "Getting Started").0;
    assert!(app.apply_accessibility_action(&click(getting_started), CONTENT, 1.0, &ctx));
    let selected = tree(&app);
    let block = find_value(&selected, Role::MultilineTextInput, "Things to try");
    assert!(app.apply_accessibility_action(&click(block), CONTENT, 1.0, &ctx));
    assert!(app.apply_accessibility_action(
        &set_value(block, "Local accessible edit"),
        CONTENT,
        1.0,
        &ctx
    ));
    let mut confirmed = base.clone();
    for page in &mut confirmed.pages {
        for candidate in &mut page.blocks {
            if candidate.text == "Things to try" {
                candidate.text = "Remote accessible edit".into();
            }
        }
    }
    confirmed.page_mut("p-start").unwrap().title = "Getting Started".into();
    confirmed.bump_version();
    app.apply_workspace_confirmation(confirmed);
    let conflicted = tree(&app);
    assert_interactive_nodes_named(&conflicted);
    find_label(&conflicted, Role::Heading, "Conflicting changes");
    find_label(&conflicted, Role::Button, "Compare versions");
    find_label(&conflicted, Role::Button, "Keep my version");
    find_label(&conflicted, Role::Button, "Save as copy");
    let use_remote = find_label(&conflicted, Role::Button, "Use remote version").0;
    assert!(app.apply_accessibility_action(&click(use_remote), CONTENT, 1.0, &ctx));
    let confirming = tree(&app);
    assert_interactive_nodes_named(&confirming);
    find_label(
        &confirming,
        Role::Label,
        "Discard local drafts and use the remote version?",
    );
    let compare = find_label(&confirming, Role::Button, "Compare versions").0;
    assert!(app.apply_accessibility_action(&click(compare), CONTENT, 1.0, &ctx));
    let compared = tree(&app);
    assert!(
        compared.nodes.iter().any(|(_, node)| {
            node.role() == Role::Label
                && node.label().is_some_and(|label| {
                    label.contains("Local accessible edit")
                        && label.contains("Remote accessible edit")
                })
        }),
        "accessible comparison must expose local and remote values"
    );
    let confirm = find_label(&compared, Role::Button, "Confirm use remote version").0;
    assert!(app.apply_accessibility_action(&click(confirm), CONTENT, 1.0, &ctx));
    assert!(app.workspace_conflicts().is_empty());
    assert!(
        app.active_workspace()
            .pages
            .iter()
            .flat_map(|page| &page.blocks)
            .any(|block| block.text == "Remote accessible edit")
    );
    let _ = &mut base;
}

#[test]
fn accessibility_conflict_cancel_preserves_draft() {
    let (ctx, mut app) = test_app();
    let base = app.active_workspace().clone();
    let initial = tree(&app);
    let getting_started = find_label(&initial, Role::Link, "Getting Started").0;
    assert!(app.apply_accessibility_action(&click(getting_started), CONTENT, 1.0, &ctx));
    let selected = tree(&app);
    let block = find_value(&selected, Role::MultilineTextInput, "Things to try");
    assert!(app.apply_accessibility_action(&click(block), CONTENT, 1.0, &ctx));
    assert!(app.apply_accessibility_action(
        &set_value(block, "Draft preserved"),
        CONTENT,
        1.0,
        &ctx
    ));
    let mut confirmed = base;
    for page in &mut confirmed.pages {
        for candidate in &mut page.blocks {
            if candidate.text == "Things to try" {
                candidate.text = "Remote changed".into();
            }
        }
    }
    confirmed.bump_version();
    app.apply_workspace_confirmation(confirmed);
    let conflicted = tree(&app);
    let use_remote = find_label(&conflicted, Role::Button, "Use remote version").0;
    assert!(app.apply_accessibility_action(&click(use_remote), CONTENT, 1.0, &ctx));
    let confirming = tree(&app);
    let cancel = find_label(&confirming, Role::Button, "Cancel").0;
    assert!(app.apply_accessibility_action(&click(cancel), CONTENT, 1.0, &ctx));
    assert!(!app.workspace_conflicts().is_empty());
    assert!(
        app.active_workspace()
            .pages
            .iter()
            .flat_map(|page| &page.blocks)
            .any(|block| block.text == "Draft preserved")
    );
}
