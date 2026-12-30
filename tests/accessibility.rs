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
