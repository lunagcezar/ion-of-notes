//! Client-side Yrs session tests (spec-043).

use ion_of_notes::model::{
    Block, BlockKind, PageProperty, PropertyType, PropertyValue, RichText, Workspace,
};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::ui::CrdtSession;

#[test]
fn local_edit_produces_an_update_and_projects_back() {
    let workspace = Workspace::seed("ui-crdt");
    let page = workspace.pages[0].clone();
    let block_id = page.blocks[0].id.clone();

    let mut session = CrdtSession::new();
    session.open_page(&page);
    let update = session
        .local_text(&block_id, "Hello from the editor")
        .expect("local edit")
        .expect("changed");
    assert!(!update.is_empty());

    let mut merged = page.clone();
    session.project_page(&mut merged).expect("project");
    let block = merged
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .expect("block");
    assert_eq!(block.text, "Hello from the editor");
}

#[test]
fn desktop_structure_and_property_changes_plan_a_crdt_update() {
    let workspace = Workspace::seed("ui-crdt-objects");
    let page = workspace.page("p-home").expect("page").clone();
    let mut server = WorkspaceServer::new(workspace.clone());
    let (seed, _) = server.crdt_sync("p-home", None).expect("server sync");
    let mut session = CrdtSession::new();
    session.open_empty("p-home");
    session.apply_update(&seed).expect("seed");

    let mut changed = page.clone();
    changed.blocks.insert(
        0,
        Block::new("desktop-block", BlockKind::Paragraph, "From the desktop"),
    );
    changed.properties.insert(
        "priority".to_string(),
        PageProperty::new(
            "priority",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("High")]),
        ),
    );
    let mut changed_workspace = workspace.clone();
    *changed_workspace.page_mut("p-home").expect("page") = changed.clone();

    let update = session
        .plan_page_changes(&page, &changed, &workspace, &changed_workspace)
        .expect("plan")
        .expect("update");
    server
        .apply_crdt_update("p-home", &update, "m-owner")
        .expect("apply");
    let projected = server.workspace.page("p-home").expect("page");
    assert_eq!(
        projected.blocks.first().map(|block| block.id.as_str()),
        Some("desktop-block")
    );
    assert_eq!(
        projected.properties.get("priority"),
        changed.properties.get("priority")
    );
}

#[test]
fn desktop_row_changes_plan_a_crdt_update() {
    let mut workspace = Workspace::seed("ui-crdt-rows");
    workspace.ensure_data_sources();
    let page = workspace.page("p-tasks").expect("page").clone();
    let data_source_id = "ds-p-tasks";
    let row = workspace
        .data_source(data_source_id)
        .expect("data source")
        .rows[0]
        .clone();
    let mut session = CrdtSession::new();
    let mut server = WorkspaceServer::new(workspace.clone());
    let (seed, _) = server.crdt_sync("p-tasks", None).expect("server sync");
    session.open_empty("p-tasks");
    session.apply_update(&seed).expect("seed");

    let mut changed_workspace = workspace.clone();
    let changed_row = changed_workspace
        .data_source_mut(data_source_id)
        .expect("data source")
        .rows
        .iter_mut()
        .find(|candidate| candidate.id == row.id)
        .expect("row");
    changed_row.properties.insert(
        "assignee".to_string(),
        PageProperty::new(
            "assignee",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("Morgan")]),
        ),
    );
    let changed_page = changed_workspace.page("p-tasks").expect("page").clone();

    let update = session
        .plan_page_changes(&page, &changed_page, &workspace, &changed_workspace)
        .expect("plan")
        .expect("update");
    server
        .apply_crdt_update("p-tasks", &update, "m-owner")
        .expect("apply");
    let projected = server
        .workspace
        .data_source(data_source_id)
        .expect("data source")
        .rows
        .iter()
        .find(|candidate| candidate.id == row.id)
        .expect("row");
    assert_eq!(
        projected.properties.get("assignee"),
        changed_workspace
            .data_source(data_source_id)
            .expect("data source")
            .rows
            .iter()
            .find(|candidate| candidate.id == row.id)
            .expect("row")
            .properties
            .get("assignee")
    );
}

#[test]
fn empty_session_applies_server_update_without_duplicating_text() {
    let workspace = Workspace::seed("ui-crdt");
    let page = workspace.pages[0].clone();
    let mut server = WorkspaceServer::new(workspace);
    let (update, _) = server.crdt_sync(&page.id, None).expect("server sync");

    let mut session = CrdtSession::new();
    session.open_empty(&page.id);
    session.apply_update(&update).expect("apply server update");
    session.baseline_page(&page);

    let mut projected = page.clone();
    session.project_page(&mut projected).expect("project");
    assert_eq!(projected.blocks[0].text, page.blocks[0].text);
}

#[test]
fn two_client_sessions_converge() {
    let workspace = Workspace::seed("ui-crdt");
    let page = workspace.pages[0].clone();
    let block_id = page.blocks[0].id.clone();

    let mut left = CrdtSession::new();
    let mut right = CrdtSession::new();
    left.open_page(&page);
    // Real clients start empty and sync the server document before editing;
    // seed the second session from the first so incremental updates share
    // their dependencies.
    right.open_empty(&page.id);
    let seed = left.full_update();
    right.apply_update(&seed).expect("seed right");
    right.baseline_page(&page);

    let update_left = left
        .local_text(&block_id, "left")
        .expect("left edit")
        .expect("changed");
    let update_right = right
        .local_text(&block_id, "right")
        .expect("right edit")
        .expect("changed");

    left.apply_update(&update_right).expect("left merge");
    right.apply_update(&update_left).expect("right merge");

    let mut left_page = page.clone();
    let mut right_page = page.clone();
    left.project_page(&mut left_page).expect("project");
    right.project_page(&mut right_page).expect("project");
    let left_text = left_page
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .unwrap()
        .text
        .clone();
    let right_text = right_page
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .unwrap()
        .text
        .clone();
    assert_eq!(
        left_text,
        right_text,
        "seed update {} left {:?} right {:?}",
        update_left.len(),
        left.state_vector(),
        right.state_vector()
    );
}

#[test]
fn unchanged_text_does_not_emit_an_update() {
    let workspace = Workspace::seed("ui-crdt");
    let page = workspace.pages[0].clone();
    let block_id = page.blocks[0].id.clone();
    let mut session = CrdtSession::new();
    session.open_page(&page);
    let text = page.blocks[0].plain_text();
    assert!(
        session
            .local_text(&block_id, &text)
            .expect("no-op")
            .is_none()
    );
}

#[test]
fn a_block_created_by_split_can_sync_its_text() {
    let workspace = Workspace::seed("ui-crdt");
    let mut page = workspace.pages[0].clone();
    let mut session = CrdtSession::new();
    session.open_page(&page);

    let new_block = Block::new("split-block", BlockKind::Paragraph, "");
    page.blocks.insert(1, new_block.clone());
    session.sync_new_blocks(&page);
    let update = session
        .local_text(&new_block.id, "typed after Enter")
        .expect("local edit")
        .expect("changed");
    assert!(!update.is_empty());

    session.project_page(&mut page).expect("project");
    let projected = page
        .blocks
        .iter()
        .find(|block| block.id == new_block.id)
        .expect("new block");
    assert_eq!(projected.text, "typed after Enter");
}

#[test]
fn desktop_local_edits_use_utf8_byte_offsets_for_unicode_text() {
    let workspace = Workspace::seed("ui-crdt-unicode");
    let mut page = workspace.pages[0].clone();
    let block_id = page.blocks[0].id.clone();
    page.blocks[0].text = "Café 😀 fim".into();
    let mut session = CrdtSession::new();
    session.open_page(&page);

    for next in [
        "Café 😀 fim!",
        "Café 😀 novo fim",
        "Café fim",
        "Ação 💙",
        "Acao",
    ] {
        let update = session
            .local_text(&block_id, next)
            .expect("unicode local edit")
            .expect("text changed");
        assert!(!update.is_empty(), "{next}");
        let mut projected = page.clone();
        session.project_page(&mut projected).expect("project");
        assert_eq!(projected.blocks[0].text, next);
        page = projected;
    }
}

#[test]
fn tracked_edit_reports_the_character_delta_for_anchor_rebasing() {
    let workspace = Workspace::seed("ui-crdt-anchor");
    let page = workspace.pages[0].clone();
    let block_id = page.blocks[0].id.clone();
    let old = page.blocks[0].text.clone();
    let mut session = CrdtSession::new();
    session.open_page(&page);
    let edit = session
        .track_text(&block_id, &format!("X{old}"))
        .expect("a tracked edit");
    assert_eq!(edit.at, 0);
    assert_eq!(edit.delete, 0);
    assert_eq!(edit.insert, "X");
    let update = session
        .apply_text_edit(&block_id, &edit)
        .expect("apply the tracked edit");
    assert!(!update.is_empty());
    let mut merged = page.clone();
    session.project_page(&mut merged).expect("project");
    assert!(merged.blocks[0].text.starts_with('X'));
}

#[test]
fn checkpoint_reset_merges_non_overlapping_remote_and_offline_text() {
    use ion_of_notes::server::{ApiRequest, Method, OWNER_TOKEN, RequestTransport};

    let base_text = "A reunião será amanhã.";
    let local_text = "A reunião será sexta-feira.";
    let remote_text = "A reunião será amanhã, às 14h.";
    let mut workspace = Workspace::seed("ui-crdt-merge-example");
    let block_id = workspace.page("p-home").unwrap().blocks[0].id.clone();
    workspace
        .page_mut("p-home")
        .unwrap()
        .blocks[0]
        .apply_plain_text(base_text);
    let base_page = workspace.page("p-home").unwrap().clone();
    let mut server = WorkspaceServer::new(workspace.clone());
    let initial = server
        .crdt_sync_with_generation("p-home", None, None)
        .expect("initial sync");
    let mut session = CrdtSession::new();
    session.open_empty("p-home");
    session.set_generation(initial.generation);
    session.apply_update(&initial.update).expect("seed");
    session.baseline_page(&base_page);

    let update = session
        .local_text(&block_id, local_text)
        .expect("local edit")
        .expect("changed");
    assert!(!update.is_empty());
    let mut local_page = base_page.clone();
    local_page.blocks[0].apply_plain_text(local_text);

    server.set_crdt_checkpoint_history_ops(0);
    let mut changed = base_page.clone();
    changed.blocks[0].apply_plain_text(remote_text);
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            "/api/pages/p-home",
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);
    let stale = server
        .crdt_sync_with_generation(
            "p-home",
            Some(&session.state_vector()),
            Some(initial.generation),
        )
        .expect("stale sync");
    let rebase = session
        .rebase_after_reset(&stale.update, stale.generation, &base_page, &local_page)
        .expect("rebased");
    assert_eq!(
        rebase.page.blocks[0].text,
        "A reunião será sexta-feira, às 14h."
    );
    assert!(rebase.conflicts.is_empty());

    server.set_crdt_checkpoint_history_ops(usize::MAX);
    for edit in &rebase.edits {
        server
            .apply_crdt_update_with_generation(
                "p-home",
                &edit.update,
                "m-owner",
                Some(stale.generation),
            )
            .expect("apply rebased");
    }
    if let Some(update) = &rebase.other_update {
        server
            .apply_crdt_update_with_generation(
                "p-home",
                update,
                "m-owner",
                Some(stale.generation),
            )
            .expect("apply rebased metadata");
    }
    assert_eq!(
        server.workspace.page("p-home").unwrap().blocks[0].text,
        "A reunião será sexta-feira, às 14h."
    );
}

#[test]
fn checkpoint_reset_preserves_overlapping_text_as_explicit_conflict() {
    use ion_of_notes::server::{ApiRequest, Method, OWNER_TOKEN, RequestTransport};

    let mut workspace = Workspace::seed("ui-crdt-overlap");
    let block_id = workspace.page("p-home").unwrap().blocks[0].id.clone();
    workspace
        .page_mut("p-home")
        .unwrap()
        .blocks[0]
        .apply_plain_text("Hello");
    let base_page = workspace.page("p-home").unwrap().clone();
    let mut server = WorkspaceServer::new(workspace.clone());
    let initial = server
        .crdt_sync_with_generation("p-home", None, None)
        .expect("initial sync");
    let mut session = CrdtSession::new();
    session.open_empty("p-home");
    session.set_generation(initial.generation);
    session.apply_update(&initial.update).expect("seed");
    session.baseline_page(&base_page);
    session
        .local_text(&block_id, "Hello local")
        .expect("local")
        .expect("changed");
    let mut local_page = base_page.clone();
    local_page.blocks[0].apply_plain_text("Hello local");

    server.set_crdt_checkpoint_history_ops(0);
    let mut changed = base_page.clone();
    changed.blocks[0].apply_plain_text("Hello remote");
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            "/api/pages/p-home",
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200);
    let stale = server
        .crdt_sync_with_generation(
            "p-home",
            Some(&session.state_vector()),
            Some(initial.generation),
        )
        .expect("stale sync");
    let rebase = session
        .rebase_after_reset(&stale.update, stale.generation, &base_page, &local_page)
        .expect("rebased");
    assert_eq!(rebase.page.blocks[0].text, "Hello local");
    assert_eq!(rebase.conflicts.len(), 1);
    assert_eq!(rebase.conflicts[0].remote, "Hello remote");
    assert_eq!(rebase.conflicts[0].local, "Hello local");
    assert!(rebase.conflicts[0].target.starts_with("block:"));
}

#[test]
fn checkpoint_reset_preserves_offline_properties_and_new_blocks() {
    use ion_of_notes::model::ParentDto;
    use ion_of_notes::server::{ApiRequest, Method, OWNER_TOKEN, RequestTransport};

    let mut workspace = Workspace::seed("ui-crdt-metadata");
    let property = PageProperty::new(
        "priority",
        PropertyType::RichText,
        PropertyValue::RichText(vec![RichText::text("Low")]),
    );
    workspace
        .page_mut("p-home")
        .unwrap()
        .properties
        .insert("priority".to_string(), property.clone());
    let base_page = workspace.page("p-home").unwrap().clone();
    let mut server = WorkspaceServer::new(workspace.clone());
    let initial = server
        .crdt_sync_with_generation("p-home", None, None)
        .expect("initial sync");
    let mut session = CrdtSession::new();
    session.open_empty("p-home");
    session.set_generation(initial.generation);
    session.apply_update(&initial.update).expect("seed");
    session.baseline_page(&base_page);

    let mut local_page = base_page.clone();
    local_page.properties.insert(
        "priority".to_string(),
        PageProperty::new(
            "priority",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("High")]),
        ),
    );
    let mut new_block = Block::new("offline-new", BlockKind::Paragraph, "Offline new block");
    new_block.parent_block = None;
    local_page.blocks.push(new_block.clone());
    let _ = ParentDto::Page {
        page_id: "p-home".to_string(),
    };

    server.set_crdt_checkpoint_history_ops(0);
    let mut changed = base_page.clone();
    changed.title = "Remote title".to_string();
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            "/api/pages/p-home",
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200);
    let stale = server
        .crdt_sync_with_generation(
            "p-home",
            Some(&session.state_vector()),
            Some(initial.generation),
        )
        .expect("stale sync");
    let rebase = session
        .rebase_after_reset(&stale.update, stale.generation, &base_page, &local_page)
        .expect("rebased");
    assert_eq!(rebase.page.title, "Remote title");
    assert_eq!(
        rebase.page.properties.get("priority"),
        local_page.properties.get("priority")
    );
    assert!(
        rebase
            .page
            .blocks
            .iter()
            .any(|block| block.id == "offline-new" && block.text == "Offline new block")
    );
    assert!(rebase.other_update.is_some());

    server.set_crdt_checkpoint_history_ops(usize::MAX);
    for edit in &rebase.edits {
        server
            .apply_crdt_update_with_generation(
                "p-home",
                &edit.update,
                "m-owner",
                Some(stale.generation),
            )
            .expect("apply text");
    }
    if let Some(update) = &rebase.other_update {
        server
            .apply_crdt_update_with_generation(
                "p-home",
                update,
                "m-owner",
                Some(stale.generation),
            )
            .expect("apply metadata");
    }
    let page = server.workspace.page("p-home").expect("page");
    assert_eq!(page.title, "Remote title");
    assert_eq!(
        page.properties.get("priority").map(|property| &property.value),
        Some(&PropertyValue::RichText(vec![RichText::text("High")]))
    );
    assert!(page.blocks.iter().any(|block| {
        block.id == "offline-new" && block.text == "Offline new block"
    }));
}

#[test]
fn stale_generation_client_rebases_offline_edit_after_checkpoint_reset() {
    use ion_of_notes::server::{ApiRequest, Method, OWNER_TOKEN, RequestTransport};

    let workspace = Workspace::seed("ui-crdt-reset-rebase");
    let page = workspace.page("p-home").expect("page").clone();
    let block_id = page.blocks[0].id.clone();
    let mut server = WorkspaceServer::new(workspace.clone());
    let initial = server
        .crdt_sync_with_generation("p-home", None, None)
        .expect("initial sync");
    let mut session = CrdtSession::new();
    session.open_empty("p-home");
    session.set_generation(initial.generation);
    session.apply_update(&initial.update).expect("seed");
    session.baseline_page(&page);

    let local_update = session
        .local_text(&block_id, "offline local edit")
        .expect("local edit")
        .expect("changed");
    assert!(!local_update.is_empty());
    let mut local_page = page.clone();
    local_page.blocks[0].apply_plain_text("offline local edit");

    server.set_crdt_checkpoint_history_ops(0);
    let mut changed = page.clone();
    changed.title = "Remote checkpoint title".into();
    changed.blocks[1].apply_plain_text("remote second body");
    let response = server.handle(
        &ApiRequest::new(
            Method::Patch,
            "/api/pages/p-home",
            Some(serde_json::to_string(&changed).unwrap()),
        )
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}")),
    );
    assert_eq!(response.status, 200, "{}", response.body);

    let stale = server
        .crdt_sync_with_generation(
            "p-home",
            Some(&session.state_vector()),
            Some(initial.generation),
        )
        .expect("stale sync");
    assert!(stale.reset_required);
    let rebase = session
        .rebase_after_reset(&stale.update, stale.generation, &page, &local_page)
        .expect("rebased reset");
    assert_eq!(rebase.server_page.title, "Remote checkpoint title");
    assert_eq!(rebase.server_page.blocks[0].text, page.blocks[0].text);
    assert_eq!(rebase.server_page.blocks[1].text, "remote second body");
    assert_eq!(rebase.page.title, "Remote checkpoint title");
    assert_eq!(rebase.page.blocks[0].text, "offline local edit");
    assert_eq!(rebase.page.blocks[1].text, "remote second body");
    assert_eq!(rebase.edits.len(), 1);
    assert_eq!(rebase.edits[0].block_id, block_id);

    server.set_crdt_checkpoint_history_ops(usize::MAX);
    for edit in &rebase.edits {
        server
            .apply_crdt_update_with_generation(
                "p-home",
                &edit.update,
                "m-owner",
                Some(stale.generation),
            )
            .expect("apply rebased edit");
    }
    let final_sync = server
        .crdt_sync_with_generation("p-home", None, None)
        .expect("final sync");
    assert_eq!(final_sync.generation, stale.generation);
    let projected = server.workspace.page("p-home").expect("page");
    assert_eq!(projected.title, "Remote checkpoint title");
    assert_eq!(projected.blocks[0].text, "offline local edit");
    assert_eq!(projected.blocks[1].text, "remote second body");
}
