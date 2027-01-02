//! Tests for the pure workspace data model (public API only).

use ion_of_notes::model::{
    Annotations, Block, BlockKind, BlockReaction, Comment, CommentDto, Page, PageDiff, ParentDto,
    PropertyType, RichText, SidebarLayout, SidebarSectionSource, TableRow, UserRef, Workspace,
    WorkspaceError,
};

fn block(id: &str, kind: BlockKind, text: &str) -> Block {
    Block::new(id, kind, text)
}

fn page(id: &str, title: &str, parent: Option<&str>) -> Page {
    let mut p = Page::new(id, title, "P");
    p.parent = parent.map(|s| s.to_string());
    p
}

#[test]
fn seed_has_expected_pages() {
    let ws = Workspace::seed("ion-of-notes");
    assert_eq!(ws.name, "ion-of-notes");
    assert_eq!(ws.version, 0);
    let titles: Vec<&str> = ws.pages.iter().map(|p| p.title.as_str()).collect();
    for expected in ["Home", "Getting Started", "Projects", "Tasks", "Notes"] {
        assert!(
            titles.contains(&expected),
            "missing seeded page: {expected}"
        );
    }
    assert!(
        ws.pages.iter().any(|p| !p.rows.is_empty()),
        "Tasks page should have table rows"
    );
}

#[test]
fn image_moves_append_and_require_an_atomic_snapshot() {
    let mut workspace = Workspace::seed("Image move");
    let image = block("image-block", BlockKind::Image, "A caption");
    workspace
        .page_mut("p-home")
        .unwrap()
        .blocks
        .push(image.clone());
    workspace.blocks_changed();
    let before = workspace.clone();

    assert!(!workspace.relocate_image("p-home", "image-block", Some("missing")));
    assert!(workspace.relocate_image("p-home", "image-block", Some("p-notes")));
    assert_eq!(
        workspace.page("p-notes").unwrap().blocks.last(),
        Some(&image)
    );
    assert_eq!(
        workspace.page_id_for_block("image-block").as_deref(),
        Some("p-notes")
    );
    assert!(before.diff(&workspace).requires_full_replace());
    assert!(workspace.relocate_image("p-notes", "image-block", None));
    assert!(workspace.block("image-block").is_none());
}

#[test]
fn view_row_indices_materialize_the_same_rows_as_the_legacy_query() {
    let mut ws = Workspace::seed("indices");
    ws.ensure_data_sources();
    ws.ensure_views();
    let view = ws.view("view-ds-p-tasks").expect("default view").clone();

    let expected = ws.query_view_rows(&view, None, None);
    let indices = ws.query_view_row_indices(&view, None, None);
    let rows = ws.view_rows(&view);
    let materialized: Vec<Page> = indices.iter().map(|&index| rows[index].clone()).collect();
    assert_eq!(expected, materialized);
    assert_eq!(indices.len(), rows.len());
}

#[test]
fn randomized_workspace_mutations_keep_indices_and_block_ownership_consistent() {
    use std::collections::HashSet;

    let mut workspace = Workspace::seed("invariants");
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        state
    };

    for step in 0..400 {
        match next() % 5 {
            0 => {
                let parent = if workspace.pages.is_empty() || next() % 2 == 0 {
                    None
                } else {
                    let index = (next() as usize) % workspace.pages.len();
                    Some(workspace.pages[index].id.clone())
                };
                let mut page = Page::new(format!("f-{step}"), format!("Fuzz {step}"), "P");
                page.parent = parent;
                let _ = workspace.add_page(page);
            }
            1 if !workspace.pages.is_empty() => {
                let index = (next() as usize) % workspace.pages.len();
                let id = workspace.pages[index].id.clone();
                let _ = workspace.remove_page(&id);
            }
            2 if !workspace.pages.is_empty() => {
                let index = (next() as usize) % workspace.pages.len();
                let page_id = workspace.pages[index].id.clone();
                if let Some(page) = workspace.page_mut(&page_id) {
                    page.blocks.push(Block::new(
                        format!("fuzz-block-{step}"),
                        BlockKind::Paragraph,
                        format!("block {step}"),
                    ));
                }
            }
            3 if !workspace.pages.is_empty() => {
                let page_index = (next() as usize) % workspace.pages.len();
                let page_id = workspace.pages[page_index].id.clone();
                if let Some(page) = workspace.page_mut(&page_id)
                    && !page.blocks.is_empty()
                {
                    let block_index = (next() as usize) % page.blocks.len();
                    page.blocks[block_index].text = format!("edited {step}");
                }
            }
            _ => workspace.bump_version(),
        }

        let page_ids: HashSet<&str> = workspace.pages.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            page_ids.len(),
            workspace.pages.len(),
            "page ids stay unique"
        );
        for page in &workspace.pages {
            assert_eq!(
                workspace.page(&page.id).map(|found| found.id.as_str()),
                Some(page.id.as_str())
            );
            let children: HashSet<&str> = workspace
                .children(Some(page.id.as_str()))
                .into_iter()
                .map(|child| child.id.as_str())
                .collect();
            let expected: HashSet<&str> = workspace
                .pages
                .iter()
                .filter(|candidate| candidate.parent.as_deref() == Some(page.id.as_str()))
                .map(|candidate| candidate.id.as_str())
                .collect();
            assert_eq!(children, expected);
            assert!(!workspace.breadcrumbs(&page.id).is_empty());
            for block in &page.blocks {
                assert_eq!(
                    workspace.page_id_for_block(&block.id).as_deref(),
                    Some(page.id.as_str())
                );
            }
        }
        for result in workspace.search("Fuzz") {
            assert!(workspace.page(&result.page_id).is_some());
        }
        assert!(workspace.block_count() >= workspace.pages.len() as u64);
    }
}

#[test]
fn duplicate_page_id_is_rejected() {
    let mut ws = Workspace::new("w");
    ws.add_page(page("a", "A", None)).unwrap();
    assert_eq!(
        ws.add_page(page("a", "B", None)),
        Err(WorkspaceError::DuplicateId("a".to_string()))
    );
    assert_eq!(ws.pages.len(), 1);
}

#[test]
fn removing_page_removes_descendants() {
    let mut ws = Workspace::new("w");
    ws.add_page(page("a", "A", None)).unwrap();
    ws.add_page(page("b", "B", Some("a"))).unwrap();
    ws.add_page(page("c", "C", Some("b"))).unwrap();
    ws.add_page(page("d", "D", None)).unwrap();
    let removed = ws.remove_page("a").unwrap();
    assert_eq!(removed.len(), 3);
    assert!(removed.contains(&"a".to_string()));
    assert!(removed.contains(&"c".to_string()));
    assert!(ws.page("a").is_none());
    assert!(ws.page("b").is_none());
    assert!(ws.page("c").is_none());
    assert!(ws.page("d").is_some());
}

#[test]
fn breadcrumbs_are_root_first() {
    let mut ws = Workspace::new("w");
    ws.add_page(page("a", "A", None)).unwrap();
    ws.add_page(page("b", "B", Some("a"))).unwrap();
    ws.add_page(page("c", "C", Some("b"))).unwrap();
    assert_eq!(ws.breadcrumbs("c"), vec!["A", "B", "C"]);
    assert!(ws.breadcrumbs("missing").is_empty());
}

#[test]
fn search_ranks_title_above_body_and_ignores_case() {
    let mut ws = Workspace::new("w");
    let mut notes = page("notes", "Notes", None);
    notes
        .blocks
        .push(block("b1", BlockKind::Paragraph, "The roadmap lives here"));
    ws.add_page(notes).unwrap();
    ws.add_page(page("road", "Roadmap", None)).unwrap();
    let results = ws.search("ROAD");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].page_id, "road");
    assert!(results[0].score > results[1].score);
}

#[test]
fn search_cache_tracks_page_block_and_remove_edits() {
    let mut ws = Workspace::new("w");
    let mut p = page("p", "P", None);
    p.blocks.push(block("b1", BlockKind::Paragraph, "alpha"));
    ws.add_page(p).unwrap();
    assert!(ws.search("beta").is_empty());

    ws.block_mut("b1").unwrap().text = "beta".to_string();
    assert_eq!(ws.search("beta").len(), 1);

    ws.page_mut("p").unwrap().title = "Beta page".to_string();
    assert_eq!(ws.search("beta page")[0].page_id, "p");

    ws.remove_page("p").unwrap();
    assert!(ws.search("beta").is_empty());
}

#[test]
fn plain_text_joins_block_text() {
    let mut p = page("p", "P", None);
    p.blocks.push(block("b1", BlockKind::Paragraph, "Hello"));
    p.blocks.push(block("b2", BlockKind::Divider, ""));
    p.blocks.push(block("b3", BlockKind::Todo, "world"));
    assert_eq!(p.plain_text(), "Hello world");
}

#[test]
fn workspace_json_roundtrip() {
    let ws = Workspace::seed("roundtrip");
    let json = serde_json::to_string(&ws).unwrap();
    let back: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(ws, back);
}

#[test]
fn toggle_todo_flips_only_that_block() {
    let mut p = page("p", "P", None);
    p.blocks.push(block("t", BlockKind::Todo, "task"));
    p.blocks.push(block("x", BlockKind::Paragraph, "other"));
    let other = p.blocks[1].clone();
    assert!(!p.blocks[0].checked);
    assert!(p.blocks[0].toggle_todo());
    assert!(p.blocks[0].checked);
    assert!(!p.blocks[0].toggle_todo());
    assert_eq!(p.blocks[1], other);
}

#[test]
fn set_kind_preserves_text_and_id() {
    let mut b = block("b", BlockKind::Paragraph, "keep me");
    b.set_kind(BlockKind::Heading2);
    assert_eq!(b.kind, BlockKind::Heading2);
    assert_eq!(b.text, "keep me");
    assert_eq!(b.id, "b");
}

#[test]
fn bump_version_increments_once() {
    let mut ws = Workspace::new("w");
    assert_eq!(ws.version, 0);
    ws.bump_version();
    assert_eq!(ws.version, 1);
}

#[test]
fn children_and_favorites_are_filtered() {
    let mut ws = Workspace::new("w");
    let mut fav = page("a", "A", None);
    fav.favorite = true;
    ws.add_page(fav).unwrap();
    ws.add_page(page("b", "B", Some("a"))).unwrap();
    ws.add_page(page("c", "C", None)).unwrap();
    assert_eq!(ws.children(None).len(), 2);
    assert_eq!(ws.children(Some("a")).len(), 1);
    assert_eq!(ws.favorites().len(), 1);
    assert_eq!(ws.favorites()[0].title, "A");
}

#[test]
fn diff_detects_typed_database_mutations() {
    let mut before = Workspace::seed("diff database");
    before.ensure_data_sources();
    before.ensure_views();
    let mut after = before.clone();
    assert!(before.diff(&after).is_empty());
    after
        .add_data_source_property("ds-p-tasks", "Priority", PropertyType::Number)
        .expect("property");
    let diff = before.diff(&after);
    assert!(diff.databases_changed);
    assert!(diff.requires_full_replace());
    assert!(!diff.is_empty());
}

#[test]
fn workspace_diff_detects_changed_added_removed_and_reordered_pages() {
    let mut before = Workspace::new("w");
    before.add_page(page("a", "A", None)).unwrap();
    before.add_page(page("b", "B", None)).unwrap();

    let mut changed = before.clone();
    changed.page_mut("a").unwrap().title = "A2".to_string();
    let diff = before.diff(&changed);
    assert_eq!(diff.changed, vec!["a"]);
    assert!(diff.added.is_empty());
    assert!(diff.removed.is_empty());
    assert!(!diff.reordered);
    assert!(!diff.requires_full_replace());

    let mut added = before.clone();
    added.add_page(page("c", "C", None)).unwrap();
    let diff = before.diff(&added);
    assert_eq!(diff.added, vec!["c"]);
    assert!(diff.requires_full_replace());

    let mut removed = before.clone();
    removed.remove_page("b").unwrap();
    let diff = before.diff(&removed);
    assert_eq!(diff.removed, vec!["b"]);
    assert!(diff.requires_full_replace());

    let mut reordered = before.clone();
    reordered.pages.swap(0, 1);
    let diff = before.diff(&reordered);
    assert!(diff.reordered);
    assert!(diff.requires_full_replace());

    assert_eq!(before.diff(&before), PageDiff::default());
    assert!(before.diff(&before).is_empty());
}

#[test]
fn page_action_flags_and_comments_roundtrip() {
    let mut page = page("p", "P", None);
    assert!(!page.show_toc);
    assert!(!page.discussions);
    assert!(!page.inline_comments);
    assert!(!page.archived);
    page.show_toc = true;
    page.discussions = true;
    page.inline_comments = true;
    page.archived = true;
    page.comments.push(Comment::new(
        "c1",
        "Local user",
        "A comment",
        "Nov 08, 2026 10:00",
    ));

    let json = serde_json::to_string(&page).unwrap();
    let back: Page = serde_json::from_str(&json).unwrap();
    assert_eq!(back, page);
}

#[test]
fn headings_are_filtered_for_the_table_of_contents() {
    let mut page = page("p", "P", None);
    page.blocks = vec![
        Block::new("h1", BlockKind::Heading1, "Title"),
        Block::new("p", BlockKind::Paragraph, "Body"),
        Block::new("h2", BlockKind::Heading2, ""),
    ];
    let headings = page.headings();
    assert_eq!(headings.len(), 1);
    assert_eq!(headings[0].text, "Title");
}

#[test]
fn favorites_and_search_ignore_archived_pages() {
    let mut ws = Workspace::new("w");
    let mut archived = page("a", "Archived", None);
    archived.favorite = true;
    archived.archived = true;
    archived
        .blocks
        .push(block("b", BlockKind::Paragraph, "needle"));
    ws.add_page(archived).unwrap();
    assert!(ws.favorites().is_empty());
    assert!(ws.search("needle").is_empty());
}

#[test]
fn workspace_settings_roundtrip_through_json() {
    let mut ws = Workspace::new("w");
    ws.settings.analytics = true;
    ws.settings.allowed_domains.push("example.com".to_string());
    ws.settings.landing_page = Some("p1".to_string());
    ws.settings.sidebar_library = false;
    ws.settings.onboarding_completed = true;
    ws.settings.workspace_purpose = Some("work".to_string());

    let json = serde_json::to_string(&ws).unwrap();
    let back: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(back.settings, ws.settings);
}

#[test]
fn workspace_settings_change_requires_full_replace() {
    let mut before = Workspace::new("w");
    before.add_page(page("a", "A", None)).unwrap();

    let mut settings_changed = before.clone();
    settings_changed.settings.analytics = true;
    let diff = before.diff(&settings_changed);
    assert!(diff.settings_changed);
    assert!(diff.requires_full_replace());

    let mut name_changed = before.clone();
    name_changed.name = "renamed".to_string();
    let diff = before.diff(&name_changed);
    assert!(diff.settings_changed);
    assert!(diff.requires_full_replace());
}

#[test]
fn workspace_index_finds_pages_children_and_breadcrumbs() {
    let mut ws = Workspace::new("w");
    ws.add_page(page("a", "A", None)).unwrap();
    ws.add_page(page("b", "B", Some("a"))).unwrap();
    ws.add_page(page("c", "C", Some("b"))).unwrap();

    assert_eq!(ws.page("a").unwrap().title, "A");
    assert_eq!(ws.page("c").unwrap().title, "C");
    assert_eq!(ws.children(None).len(), 1);
    assert_eq!(ws.children(Some("a")).len(), 1);
    assert_eq!(ws.children(Some("b")).len(), 1);
    assert_eq!(ws.breadcrumbs("c"), vec!["A", "B", "C"]);

    ws.remove_page("a").unwrap();
    assert!(ws.page("a").is_none());
    assert!(ws.page("c").is_none());

    ws.add_page(page("d", "D", None)).unwrap();
    let json = serde_json::to_string(&ws).unwrap();
    let back: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(back, ws);
    assert_eq!(back.page("d").unwrap().title, "D");
    assert!(back.page("a").is_none());
}

#[test]
fn workspace_index_falls_back_after_direct_page_mutation() {
    let mut ws = Workspace::new("w");
    ws.pages.push(page("direct", "Direct", None));
    assert_eq!(ws.page("direct").unwrap().title, "Direct");
    ws.page_mut("direct").unwrap().title = "Changed".to_string();
    assert_eq!(ws.page("direct").unwrap().title, "Changed");
}

#[test]
fn workspace_index_survives_a_page_reorder() {
    let mut ws = Workspace::new("w");
    ws.add_page(page("a", "A", None)).unwrap();
    ws.add_page(page("b", "B", None)).unwrap();
    ws.pages.swap(0, 1);
    assert_eq!(ws.page("a").unwrap().title, "A");
    assert_eq!(ws.page("b").unwrap().title, "B");
}

#[test]
fn block_kind_labels_are_unique() {
    let labels: Vec<&str> = BlockKind::all().iter().map(|k| k.label()).collect();
    let unique: std::collections::HashSet<&str> = labels.iter().copied().collect();
    assert_eq!(labels.len(), unique.len());
    assert_eq!(BlockKind::Divider.label(), "Divider");
}

#[test]
fn new_pages_default_to_the_workspace_owner_and_hidden_sections_are_skipped() {
    let page = Page::new("p", "Title", "");
    assert_eq!(page.created_by, "Workspace Owner");

    let mut layout = SidebarLayout::default();
    layout.sections[0].hidden = true;
    assert_eq!(layout.visible_sections().count(), 1);
}

#[test]
fn subpage_blocks_follow_the_last_subpage_run() {
    let mut parent = Page::new("p", "Parent", "");
    parent.blocks.clear();
    parent
        .blocks
        .push(Block::new("b1", BlockKind::Paragraph, "Intro"));
    parent.append_subpage("child-1");
    parent.append_subpage("child-2");
    assert_eq!(parent.blocks.len(), 3);
    assert_eq!(parent.blocks[1].kind, BlockKind::ChildPage);
    assert_eq!(parent.blocks[1].text, "child-1");
    assert_eq!(parent.blocks[2].text, "child-2");

    // A normal block after the run starts a new run for later subpages.
    parent
        .blocks
        .push(Block::new("b2", BlockKind::Paragraph, "After"));
    parent.append_subpage("child-3");
    assert_eq!(parent.blocks.last().unwrap().text, "child-3");
    assert_eq!(parent.blocks[3].kind, BlockKind::Paragraph);
    assert_eq!(parent.blocks[4].kind, BlockKind::ChildPage);
    assert!(!parent.plain_text().contains("child-1"));
}

#[test]
fn page_content_distinguishes_blank_pages_from_written_ones() {
    let mut page = Page::new("p", "Blank", "");
    page.blocks = vec![Block::new("b", BlockKind::Paragraph, "")];
    assert!(!page.has_content());
    page.blocks[0].text = "Written".to_string();
    assert!(page.has_content());
    page.blocks.clear();
    page.rows
        .push(TableRow::new("r", "Task", "Done", "Milo", "Nov 30"));
    assert!(page.has_content());
}

#[test]
fn image_assets_round_trip_with_the_workspace() {
    let mut ws = Workspace::new("w");
    let asset = ion_of_notes::model::ImageAsset::custom_emoji(
        "asset-1",
        "party",
        "image/png",
        "iVBORw0KGgo=",
        1,
        1,
    );
    ws.upsert_asset(asset.clone());
    let json = serde_json::to_string(&ws).unwrap();
    let back: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(back.asset("asset-1"), Some(&asset));
    ws.remove_asset("asset-1");
    assert!(ws.asset("asset-1").is_none());
}

#[test]
fn moving_a_page_repairs_markers_and_rejects_cycles() {
    let mut ws = Workspace::new("w");
    ws.add_page(Page::new("p1", "One", "")).unwrap();
    ws.add_page(Page::new("p2", "Two", "")).unwrap();
    let mut child = Page::new("c", "Child", "");
    child.parent = Some("p1".to_string());
    ws.add_page(child).unwrap();
    ws.normalize_subpage_lists();

    assert!(ws.move_page("c", Some("p2")));
    assert_eq!(ws.page("c").unwrap().parent.as_deref(), Some("p2"));
    assert!(
        !ws.page("p1")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage)
    );
    assert!(
        ws.page("p2")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage && block.text == "c")
    );

    // Moving a parent under its own child must be refused.
    assert!(!ws.move_page("p2", Some("c")));
    assert_eq!(ws.page("p2").unwrap().parent, None);
}

#[test]
fn subpage_lists_normalize_once_for_existing_children() {
    let mut ws = Workspace::new("w");
    ws.add_page(Page::new("p", "Parent", "")).unwrap();
    let mut child = Page::new("c", "Child", "");
    child.parent = Some("p".to_string());
    ws.add_page(child).unwrap();
    ws.normalize_subpage_lists();
    ws.normalize_subpage_lists();
    assert_eq!(
        ws.page("p")
            .unwrap()
            .blocks
            .iter()
            .filter(|block| block.kind == BlockKind::ChildPage)
            .count(),
        1
    );
}

#[test]
fn trashing_a_page_marks_its_descendants_and_cleans_subpage_lists() {
    let mut ws = Workspace::new("w");
    let mut parent = Page::new("p", "Parent", "");
    parent.blocks.clear();
    parent.append_subpage("child");
    ws.add_page(parent).unwrap();
    ws.add_page(Page::new("child", "Child", "")).unwrap();
    let mut grandchild = Page::new("grand", "Grandchild", "");
    grandchild.parent = Some("child".to_string());
    ws.add_page(grandchild).unwrap();

    let trashed = ws.trash_page("child");
    assert_eq!(trashed.len(), 2);
    assert!(ws.page("child").unwrap().trashed);
    assert!(ws.page("grand").unwrap().trashed);
    assert!(
        !ws.page("p")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage)
    );

    ws.restore_page("child");
    assert!(!ws.page("child").unwrap().trashed);
    assert!(!ws.page("grand").unwrap().trashed);
}

#[test]
fn legacy_shape_icons_are_migrated_to_the_material_prefix() {
    let mut ws = Workspace::new("w");
    ws.add_page(Page::new("s", "Star", "shape:star")).unwrap();
    ws.add_page(Page::new("u", "Unknown", "shape:old-symbol"))
        .unwrap();
    ws.normalize_legacy_icons();
    assert_eq!(ws.page("s").unwrap().icon, "icon:star");
    assert_eq!(ws.page("u").unwrap().icon, "icon:old-symbol");
}

#[test]
fn legacy_p_icons_are_cleared_when_the_title_does_not_start_with_p() {
    let mut ws = Workspace::new("w");
    let mut untitled = Page::new("u", "Untitled", "P");
    untitled.parent = None;
    let mut projects = Page::new("p", "Projects", "P");
    projects.parent = None;
    ws.add_page(untitled).unwrap();
    ws.add_page(projects).unwrap();
    ws.normalize_legacy_icons();
    assert!(ws.page("u").unwrap().icon.is_empty());
    assert_eq!(ws.page("p").unwrap().icon, "P");
}

#[test]
fn sidebar_tabs_own_sections_and_keep_at_least_one_tab() {
    let mut layout = SidebarLayout::default();
    assert_eq!(layout.tabs.len(), 1);
    layout.add_tab();
    assert_eq!(layout.tabs.len(), 2);
    let active = layout.active_tab.clone();
    layout.add_section("Reading", SidebarSectionSource::Custom);
    let section = layout.sections.last().expect("section");
    assert_eq!(section.tab, active);
    assert!(layout.remove_tab(&active));
    assert_eq!(layout.tabs.len(), 1);
    let only = layout.tabs[0].id.clone();
    assert!(!layout.remove_tab(&only));
}

#[test]
fn sidebar_layout_starts_with_favorites_and_private_and_accepts_shortcuts() {
    let mut layout = SidebarLayout::default();
    assert_eq!(layout.visible_sections().count(), 2);
    assert!(
        layout
            .sections
            .iter()
            .any(|section| section.title == "Favorites")
    );
    assert!(
        layout
            .sections
            .iter()
            .any(|section| section.title == "Private")
    );

    layout.add_shortcut("p-home", "Home");
    layout.add_shortcut("p-home", "Home");
    let custom = layout
        .sections
        .iter()
        .find(|section| section.source == SidebarSectionSource::Custom)
        .expect("a custom section is created");
    assert_eq!(custom.shortcuts.len(), 1);
    assert_eq!(custom.shortcuts[0].page_id, "p-home");

    layout.add_section("Reading", SidebarSectionSource::Custom);
    assert!(
        layout
            .sections
            .iter()
            .any(|section| section.title == "Reading")
    );
}

#[test]
fn sidebar_shortcuts_can_be_reordered_and_moved_between_sections() {
    let mut layout = SidebarLayout::default();
    layout.add_shortcut("a", "A");
    layout.add_shortcut("b", "B");
    layout.add_shortcut("c", "C");
    layout.add_shortcut("nav:inbox", "Inbox");
    let custom = layout
        .sections
        .iter()
        .find(|section| section.source == SidebarSectionSource::Custom)
        .expect("custom section")
        .id
        .clone();

    let order = |layout: &SidebarLayout, section: &str| {
        layout
            .sections
            .iter()
            .find(|item| item.id == section)
            .map(|item| {
                item.shortcuts
                    .iter()
                    .map(|shortcut| shortcut.page_id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    assert_eq!(order(&layout, &custom), ["a", "b", "c", "nav:inbox"]);

    layout.move_shortcut(&custom, "c-2", &custom, Some(0));
    assert_eq!(order(&layout, &custom), ["c", "a", "b", "nav:inbox"]);

    layout.move_shortcut(&custom, "a-0", &custom, Some(2));
    assert_eq!(order(&layout, &custom), ["c", "b", "a", "nav:inbox"]);

    layout.add_section("Reading", SidebarSectionSource::Custom);
    let reading = layout.sections.last().expect("reading").id.clone();
    layout.move_shortcut(&custom, "b-1", &reading, None);
    assert_eq!(order(&layout, &custom), ["c", "a", "nav:inbox"]);
    assert_eq!(order(&layout, &reading), ["b"]);

    let first = layout.sections[0].id.clone();
    let last = layout.sections.len() - 1;
    layout.move_section(&first, last);
    assert_eq!(layout.sections[last].id, first);
}

#[test]
fn workspace_catalog_adds_switches_and_refuses_to_remove_the_last_workspace() {
    let mut first = Workspace::seed("First");
    first.settings.id = "first".to_string();
    let mut catalog = ion_of_notes::model::WorkspaceCatalog::new(first);
    assert_eq!(catalog.active_id, "first");
    assert_eq!(catalog.summaries().len(), 1);
    assert!(catalog.summaries()[0].active);

    let mut second = Workspace::seed("Second");
    second.settings.id = "second".to_string();
    assert!(catalog.add(second));
    assert_eq!(catalog.active_id, "second");
    assert_eq!(catalog.summaries().len(), 2);
    assert!(catalog.switch("first"));
    assert_eq!(catalog.active_id, "first");

    assert!(catalog.remove("second"));
    assert_eq!(catalog.summaries().len(), 1);
    assert!(!catalog.remove("first"));
}

#[test]
fn block_lookup_uses_the_derived_index_and_survives_structural_changes() {
    let mut workspace = Workspace::seed("index");
    assert_eq!(workspace.page_id_for_block("h2").as_deref(), Some("p-home"));
    assert!(workspace.block("h2").is_some());

    let extra = block("new-block", BlockKind::Paragraph, "New");
    workspace
        .page_mut("p-start")
        .expect("page")
        .blocks
        .push(extra);
    workspace.blocks_changed();
    assert_eq!(
        workspace.page_id_for_block("new-block").as_deref(),
        Some("p-start")
    );
    assert!(workspace.block("new-block").is_some());
    assert!(workspace.block_mut("new-block").is_some());

    workspace.remove_page("p-start").expect("remove");
    assert!(workspace.page_id_for_block("new-block").is_none());
    assert!(workspace.block("new-block").is_none());
}

#[test]
fn block_reactions_roundtrip_and_unchanged_text_keeps_annotations() {
    let mut block = block("b1", BlockKind::Paragraph, "Hello");
    let annotations = Annotations {
        bold: true,
        color: "red".to_string(),
        ..Default::default()
    };
    *block.rich_text[0].annotations_mut() = annotations.clone();

    // The same text preserves the annotations (CRDT projection would
    // otherwise erase formatting on every sync).
    block.apply_plain_text("Hello");
    assert!(block.rich_text[0].annotations().bold);
    assert_eq!(block.rich_text[0].annotations().color, "red");

    // A real text change resets them because the old ranges are stale.
    block.apply_plain_text("Hello!");
    assert!(!block.rich_text[0].annotations().bold);
    assert_eq!(block.rich_text[0].annotations().color, "default");

    block.reactions.push(BlockReaction {
        emoji: "👍".to_string(),
        start: 0,
        end: 5,
        created_by: Some("Local user".to_string()),
    });
    let encoded = serde_json::to_string(&block).expect("serialize");
    let decoded: Block = serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded.reactions, block.reactions);
}

#[test]
fn diff_detects_a_comment_state_change_outside_the_page_tree() {
    let before = Workspace::seed("comment-diff");
    let mut after = before.clone();
    after.comments.push(CommentDto {
        object: "comment".to_string(),
        id: "c-diff".to_string(),
        parent: ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        discussion_id: "d-diff".to_string(),
        property_id: None,
        anchor: None,
        created_time: "Nov 30, 2026 10:00".to_string(),
        last_edited_time: "Nov 30, 2026 10:00".to_string(),
        created_by: UserRef::new("m-owner"),
        rich_text: vec![RichText::text("Diff me")],
        attachments: Vec::new(),
        display_name: None,
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: Vec::new(),
    });
    let diff = before.diff(&after);
    assert!(diff.comments_changed);
    assert!(diff.requires_full_replace());
    assert!(!diff.is_empty());
    assert!(after.diff(&after).is_empty());
}

#[test]
fn block_plain_text_editability_preserves_rich_content() {
    use ion_of_notes::model::RichText;
    let plain = Block::new("plain", BlockKind::Paragraph, "Plain");
    assert!(plain.supports_plain_text_editing());

    let mut bold = Block::new("bold", BlockKind::Paragraph, "Bold");
    let mut span = RichText::text("Bold");
    span.annotations_mut().bold = true;
    bold.rich_text = vec![span];
    assert!(!bold.supports_plain_text_editing());

    let mut linked = Block::new("link", BlockKind::Paragraph, "Link");
    linked.rich_text = vec![RichText::with_link("Link", "https://example.com")];
    assert!(!linked.supports_plain_text_editing());

    let mut multiple = Block::new("multiple", BlockKind::Paragraph, "Two spans");
    multiple.rich_text = vec![RichText::text("Two "), RichText::text("spans")];
    assert!(!multiple.supports_plain_text_editing());

    let mut equation = Block::new("equation", BlockKind::Paragraph, "x");
    equation.rich_text = vec![RichText::equation("x")];
    assert!(!equation.supports_plain_text_editing());
    assert!(!Block::new("divider", BlockKind::Divider, "").supports_plain_text_editing());
}

#[test]
fn text_diff_preserves_common_segments_and_unicode() {
    use ion_of_notes::model::TextEdit;
    fn apply(old: &str, edits: &[TextEdit]) -> String {
        let mut chars: Vec<char> = old.chars().collect();
        for edit in edits.iter().rev() {
            chars.splice(edit.at..edit.at + edit.delete, edit.insert.chars());
        }
        chars.into_iter().collect()
    }
    let cases = [
        ("Overview", "Server Overview end"),
        ("Over local view", "Server Over local view end"),
        ("Ação 😀 fim", "Pré Ação 😀 novo fim"),
        ("alpha beta gamma", "ALPHA beta gamma!"),
        ("remove start and end", "start and end"),
        ("same", "same"),
    ];
    for (old, new) in cases {
        let edits = TextEdit::diff_between(old, new);
        assert_eq!(apply(old, &edits), new, "diff {old:?} -> {new:?}");
        if old == new {
            assert!(edits.is_empty());
        }
    }
    let edits = TextEdit::diff_between("Overview", "Server Overview end");
    assert_eq!(edits.len(), 2, "common middle must stay one unchanged run");
    assert_eq!(edits[0].at, 0);
    assert_eq!(edits[0].insert, "Server ");
    assert_eq!(edits[1].at, 8);
    assert_eq!(edits[1].insert, " end");
}

#[test]
fn text_diff_preserves_anchor_across_edit_distance_boundary() {
    use ion_of_notes::model::TextEdit;
    fn apply(old: &str, edits: &[TextEdit]) -> String {
        let mut chars: Vec<char> = old.chars().collect();
        for edit in edits.iter().rev() {
            chars.splice(edit.at..edit.at + edit.delete, edit.insert.chars());
        }
        chars.into_iter().collect()
    }
    for (prefix_len, suffix_len) in [(127, 128), (128, 128), (128, 129), (200, 200)] {
        let prefix = "P".repeat(prefix_len);
        let suffix = "S".repeat(suffix_len);
        let old = "Overview";
        let new = format!("{prefix}{old}{suffix}");
        let edits = TextEdit::diff_between(old, &new);
        assert_eq!(apply(old, &edits), new);
        assert_eq!(
            edits.len(),
            2,
            "distance {} must preserve the unchanged Overview anchor: {edits:?}",
            prefix_len + suffix_len
        );
        assert!(edits.iter().all(|edit| edit.delete == 0));
        assert_eq!(edits[0].at, 0);
        assert_eq!(edits[0].insert, prefix);
        assert_eq!(edits[1].at, old.chars().count());
        assert_eq!(edits[1].insert, suffix);
    }
    let old = "Ação 😀 alpha beta gamma fim";
    let new = format!("{}{}{}", "界".repeat(160), old, "ç".repeat(170));
    let edits = TextEdit::diff_between(old, &new);
    assert_eq!(apply(old, &edits), new);
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|edit| edit.delete == 0));
}

#[test]
fn text_diff_bounds_work_on_large_unicode_replacements() {
    use ion_of_notes::model::TextEdit;

    let old = format!("Pré {} fin", "😀".repeat(12_000));
    let inserted = "界".repeat(12_000);
    let new = format!("Pré {inserted} fin");
    assert_eq!(
        TextEdit::diff_between(&old, &new),
        vec![TextEdit {
            at: 4,
            delete: 12_000,
            insert: inserted,
        }]
    );

    let middle = "interior 😀 ".repeat(8_000);
    let old = format!("x{middle}y");
    let new = format!("X{middle}Y");
    assert_eq!(
        TextEdit::diff_between(&old, &new),
        vec![
            TextEdit {
                at: 0,
                delete: 1,
                insert: "X".into()
            },
            TextEdit {
                at: 1 + middle.chars().count(),
                delete: 1,
                insert: "Y".into()
            },
        ]
    );
}

#[test]
fn text_edits_rebase_comment_anchors_in_every_direction() {
    use ion_of_notes::model::{
        CommentAnchor, TextEdit, rebase_comment_anchor, rebase_comments_for_block,
    };
    let comment = |start: usize, end: usize| CommentDto {
        object: "comment".to_string(),
        id: format!("c-{start}-{end}"),
        parent: ParentDto::Block {
            block_id: "h1".to_string(),
        },
        discussion_id: "d".to_string(),
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "h1".to_string(),
            start,
            end,
            ranges: Vec::new(),
        }),
        created_time: "Nov 30, 2026 10:00".to_string(),
        last_edited_time: "Nov 30, 2026 10:00".to_string(),
        created_by: UserRef::new("m-owner"),
        rich_text: vec![RichText::text("x")],
        attachments: Vec::new(),
        display_name: None,
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: Vec::new(),
    };

    let insertion_before = TextEdit::between("hello", "Xhello").unwrap();
    let mut before = comment(2, 4);
    assert!(rebase_comment_anchor(&mut before, "h1", &insertion_before));
    let anchor = before.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (3, 5));

    let mut at_start = comment(0, 5);
    assert!(rebase_comment_anchor(
        &mut at_start,
        "h1",
        &insertion_before
    ));
    let anchor = at_start.anchor.unwrap();
    assert_eq!(
        (anchor.start, anchor.end),
        (0, 6),
        "typing at the range start is included"
    );

    let insertion_at_end = TextEdit::between("hello", "helloX").unwrap();
    let mut after = comment(0, 5);
    assert!(!rebase_comment_anchor(&mut after, "h1", &insertion_at_end));
    let anchor = after.anchor.unwrap();
    assert_eq!(
        (anchor.start, anchor.end),
        (0, 5),
        "typing after the range stays outside"
    );

    let deletion_before = TextEdit::between("Xhello", "hello").unwrap();
    let mut deleted_before = comment(2, 4);
    assert!(rebase_comment_anchor(
        &mut deleted_before,
        "h1",
        &deletion_before
    ));
    let anchor = deleted_before.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (1, 3));

    let deletion_covering = TextEdit::between("hello world", "hello").unwrap();
    let mut covered = comment(6, 11);
    assert!(rebase_comment_anchor(
        &mut covered,
        "h1",
        &deletion_covering
    ));
    let anchor = covered.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (5, 5));

    let replacement = TextEdit::between("abcdef", "abXYZef").unwrap();
    let mut replaced = comment(2, 4);
    assert!(rebase_comment_anchor(&mut replaced, "h1", &replacement));
    let anchor = replaced.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (2, 5));

    let mut comments = vec![comment(0, 2), comment(1, 3)];
    assert_eq!(
        rebase_comments_for_block(&mut comments, "h1", &insertion_before),
        2
    );
    assert_eq!(comments[0].anchor.as_ref().unwrap().start, 0);
    assert_eq!(comments[1].anchor.as_ref().unwrap().start, 2);
}

#[test]
fn page_appearance_is_persisted_on_each_page_and_defaults_for_older_data() {
    use ion_of_notes::model::PageFont;

    let mut first = Page::new("first", "First", "");
    let second = Page::new("second", "Second", "");
    first.appearance.font = PageFont::Mono;
    first.appearance.full_width = true;
    let mut encoded = serde_json::to_value(&first).unwrap();
    assert_eq!(
        serde_json::from_value::<Page>(encoded.clone()).unwrap(),
        first
    );
    encoded.as_object_mut().unwrap().remove("appearance");
    let older = serde_json::from_value::<Page>(encoded).unwrap();
    assert_eq!(older.appearance, second.appearance);
}

#[test]
fn customizable_sidebar_shortcuts_can_move_to_another_tab_with_their_options() {
    use ion_of_notes::model::{ShortcutOpen, SidebarLayout};

    let mut layout = SidebarLayout::default();
    layout.initialize_shortcuts();
    let shortcut = layout
        .sections
        .iter_mut()
        .flat_map(|section| &mut section.shortcuts)
        .find(|entry| entry.page_id == "nav:settings")
        .unwrap();
    shortcut.settings_panel = Some("People".into());
    shortcut.open_in = ShortcutOpen::CenterPeek;
    let id = shortcut.id.clone();
    layout.move_to_tab("shortcuts-workspace", Some(&id), None);
    assert_eq!(layout.active_tab, "workspace");
    let tab = layout.tabs.last().unwrap().id.clone();
    assert!(layout.switch_tab(&tab));
    let moved = layout
        .visible_sections()
        .flat_map(|section| &section.shortcuts)
        .find(|shortcut| shortcut.id == id)
        .unwrap();
    assert_eq!(moved.settings_panel.as_deref(), Some("People"));
    assert_eq!(moved.open_in, ShortcutOpen::CenterPeek);
    let saved = serde_json::to_string(&layout).unwrap();
    assert_eq!(
        serde_json::from_str::<SidebarLayout>(&saved).unwrap(),
        layout
    );
}

#[test]
fn default_sidebar_presets_are_detached_and_optional_presets_can_be_added() {
    use ion_of_notes::model::{SidebarLayout, SidebarPreset, SidebarSectionSource};

    let mut preset = SidebarPreset::new();
    preset.is_default = true;
    preset
        .layout
        .add_section("Team", SidebarSectionSource::Custom);
    let optional = SidebarPreset::new();
    let mut personal = SidebarLayout::with_presets(
        &SidebarLayout::default(),
        &[preset.clone(), optional.clone()],
    );
    assert_eq!(personal.tabs.len(), 2);
    let added = personal.tabs.last().unwrap().id.clone();
    assert!(personal.switch_tab(&added));
    personal.add_shortcut("p-new", "Personal");
    assert!(
        preset
            .layout
            .sections
            .iter()
            .all(|section| section.shortcuts.is_empty())
    );
    assert!(personal.add_preset(&optional));
    assert!(!personal.add_preset(&optional));
    assert_eq!(
        serde_json::from_str::<SidebarLayout>(&serde_json::to_string(&personal).unwrap()).unwrap(),
        personal
    );
}

#[test]
fn sidebar_home_can_be_restored_and_a_preset_tab_can_be_reset() {
    use ion_of_notes::model::{SidebarLayout, SidebarPreset};
    let mut layout = SidebarLayout::default();
    let mut preset = SidebarPreset::new();
    preset.layout.add_shortcut("nav:library", "Library");
    assert!(layout.add_preset(&preset));
    let id = layout.active_tab.clone();
    layout.add_shortcut("temporary", "Personal edit");
    assert!(layout.reset_preset_tab(&id, &preset));
    assert_eq!(layout.active_tab, id);
    assert_eq!(
        layout
            .visible_sections()
            .flat_map(|section| &section.shortcuts)
            .map(|item| item.page_id.as_str())
            .collect::<Vec<_>>(),
        ["nav:library"]
    );
    assert!(layout.remove_tab("workspace"));
    assert!(layout.restore_home_tab());
    assert!(!layout.restore_home_tab());
    assert_eq!(layout.tabs[0].id, "workspace");
    assert_eq!(layout.active_tab, "workspace");
}

#[test]
fn page_preview_bounds_unicode_and_rich_text() {
    use ion_of_notes::model::RichText;

    let mut page = Workspace::seed("preview").pages.remove(0);
    let mut rich = Block::new("rich", BlockKind::Paragraph, "");
    rich.rich_text = vec![RichText::text("ação"), RichText::text(" 🌱")];
    page.blocks = vec![
        Block::new("marker", BlockKind::ChildPage, "hidden-id"),
        Block::new("empty", BlockKind::Paragraph, ""),
        rich,
        Block::new("more", BlockKind::Paragraph, "continua".repeat(4096)),
    ];
    assert_eq!(page.plain_text_prefix(0), "");
    assert_eq!(page.plain_text_prefix(2), "aç");
    assert_eq!(page.plain_text_prefix(9), "ação 🌱 co");
    assert_eq!(
        page.plain_text_prefix(220),
        page.plain_text().chars().take(220).collect::<String>()
    );
}

#[test]
fn workspace_snapshot_shares_pages_until_a_page_is_edited() {
    let mut workspace = Workspace::seed("snapshot");
    let first = workspace.pages[0].id.clone();
    let second = workspace.pages[1].id.clone();
    let original = serde_json::to_value(&workspace).unwrap();
    let snapshot = workspace.clone();

    assert_eq!(
        workspace.page(&first).unwrap().blocks.as_ptr(),
        snapshot.page(&first).unwrap().blocks.as_ptr(),
        "a queued snapshot must avoid copying the block tree"
    );

    workspace.page_mut(&first).unwrap().blocks[0].apply_plain_text("new content");
    assert_eq!(serde_json::to_value(&snapshot).unwrap(), original);
    assert_eq!(
        workspace.page(&second).unwrap().blocks.as_ptr(),
        snapshot.page(&second).unwrap().blocks.as_ptr()
    );
    assert_eq!(
        workspace.page(&first).unwrap().blocks[0].plain_text(),
        "new content"
    );
    assert_eq!(
        serde_json::from_value::<Workspace>(original).unwrap(),
        snapshot
    );
}

#[test]
fn editing_a_page_snapshot_shares_untouched_block_payloads() {
    let mut original = Page::new("snapshot", "Snapshot", "");
    original.blocks = vec![
        Block::new("changed", BlockKind::Paragraph, "Original first paragraph"),
        Block::new(
            "untouched",
            BlockKind::Paragraph,
            "Unchanged second paragraph",
        ),
    ];
    let mut edited = original.clone();
    edited.blocks[0].apply_plain_text("New first paragraph");

    assert_eq!(original.blocks[0].text, "Original first paragraph");
    assert_eq!(edited.blocks[0].text, "New first paragraph");
    assert_eq!(original.blocks[1], edited.blocks[1]);
    assert_eq!(
        original.blocks[1].text.as_ptr(),
        edited.blocks[1].text.as_ptr()
    );
    let json = serde_json::to_value(&edited).unwrap();
    assert_eq!(json["blocks"][1]["text"], "Unchanged second paragraph");
    assert_eq!(serde_json::from_value::<Page>(json).unwrap(), edited);
}

#[test]
fn workspace_changes_since_uses_copy_on_write_page_handles() {
    use ion_of_notes::model::{Page, Workspace};

    let mut workspace = Workspace::new("changes");
    for id in ["a", "b", "c"] {
        workspace
            .add_page(Page::new(id, format!("Page {id}"), ""))
            .unwrap();
    }
    let baseline = workspace.clone();
    assert!(baseline.changes_since(&workspace).is_empty());

    workspace.page_mut("b").unwrap().title = "Page B changed".into();
    let changes = baseline.changes_since(&workspace);
    assert_eq!(changes.changed_pages, vec!["b".to_string()]);
    assert!(changes.removed_pages.is_empty());

    let mut added = Page::new("d", "Page d", "");
    added.parent = Some("a".to_string());
    workspace.add_page(added).unwrap();
    workspace.page_mut("a").unwrap().append_subpage("d");
    let changes = baseline.changes_since(&workspace);
    assert_eq!(
        changes.changed_pages,
        vec!["a".to_string(), "b".to_string(), "d".to_string()]
    );

    workspace.remove_page("c").unwrap();
    let changes = baseline.changes_since(&workspace);
    assert!(changes.changed_pages.contains(&"a".to_string()));
    assert!(changes.changed_pages.contains(&"b".to_string()));
    assert!(changes.changed_pages.contains(&"d".to_string()));
    assert_eq!(changes.removed_pages, vec!["c".to_string()]);

    let before_reorder = workspace.clone();
    workspace.pages.swap(0, 1);
    let changes = before_reorder.changes_since(&workspace);
    assert_eq!(
        changes.changed_pages,
        vec!["b".to_string(), "a".to_string()]
    );
}

#[test]
fn restoring_a_subtree_recomposes_child_page_markers_idempotently() {
    let mut ws = Workspace::new("w");
    let mut parent = Page::new("p", "Parent", "");
    parent.blocks.clear();
    parent.append_subpage("child");
    ws.add_page(parent).unwrap();
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("p".to_string());
    ws.add_page(child).unwrap();
    let mut grandchild = Page::new("grand", "Grandchild", "");
    grandchild.parent = Some("child".to_string());
    ws.add_page(grandchild).unwrap();
    ws.normalize_subpage_lists();

    assert_eq!(ws.trash_page("child").len(), 2);
    assert!(
        !ws.page("p")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage)
    );
    assert!(
        !ws.page("child")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage)
    );

    ws.restore_page("child");
    ws.restore_page("child");
    assert!(!ws.page("child").unwrap().trashed);
    assert!(!ws.page("grand").unwrap().trashed);
    for (parent_id, child_id) in [("p", "child"), ("child", "grand")] {
        let markers = ws
            .page(parent_id)
            .unwrap()
            .blocks
            .iter()
            .filter(|block| block.kind == BlockKind::ChildPage && block.text == child_id)
            .count();
        assert_eq!(
            markers, 1,
            "{parent_id} must have exactly one child page marker for {child_id} after restore"
        );
    }
}

#[test]
fn restoring_a_descendant_restores_required_ancestors_without_siblings() {
    let mut ws = Workspace::new("restore ancestors");
    let mut parent = Page::new("p", "Parent", "");
    parent.blocks.clear();
    ws.add_page(parent).unwrap();
    let mut first = Page::new("first", "First", "");
    first.parent = Some("p".into());
    ws.add_page(first).unwrap();
    let mut second = Page::new("second", "Second", "");
    second.parent = Some("p".into());
    ws.add_page(second).unwrap();
    let mut grand = Page::new("grand", "Grand", "");
    grand.parent = Some("first".into());
    ws.add_page(grand).unwrap();
    ws.normalize_subpage_lists();

    ws.trash_page("p");
    assert!(ws.page("p").unwrap().trashed);
    assert!(ws.page("first").unwrap().trashed);
    assert!(ws.page("second").unwrap().trashed);
    assert!(ws.page("grand").unwrap().trashed);

    let restored = ws.restore_page("first");
    assert!(restored.contains(&"first".to_string()));
    assert!(restored.contains(&"p".to_string()));
    assert!(!ws.page("p").unwrap().trashed, "ancestor must be restored");
    assert!(!ws.page("first").unwrap().trashed);
    assert!(!ws.page("grand").unwrap().trashed);
    assert!(
        ws.page("second").unwrap().trashed,
        "sibling subtree stays trashed"
    );
    assert!(
        ws.pages
            .iter()
            .filter(|page| !page.trashed)
            .filter_map(|page| page.parent.as_deref())
            .all(|parent| !ws.page(parent).unwrap().trashed),
        "no active page may have a trashed parent"
    );
    assert!(
        ws.page("p")
            .unwrap()
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::ChildPage && block.text == "first")
    );
}

#[test]
fn shared_integrity_validator_rejects_trashed_parents_cycles_and_missing_markers() {
    use ion_of_notes::model::WorkspaceIntegrity;
    let mut valid = Workspace::new("integrity");
    let mut parent = Page::new("p", "Parent", "");
    parent.blocks.clear();
    valid.add_page(parent).unwrap();
    let mut child = Page::new("c", "Child", "");
    child.parent = Some("p".into());
    valid.add_page(child).unwrap();
    valid.normalize_subpage_lists();
    WorkspaceIntegrity::validate(&valid).expect("coherent hierarchy is valid");

    let mut trashed_parent = valid.clone();
    trashed_parent.page_mut("p").unwrap().trashed = true;
    assert!(
        WorkspaceIntegrity::validate(&trashed_parent).is_err(),
        "active child under trashed parent must be rejected"
    );

    let mut cycle = valid.clone();
    cycle.page_mut("p").unwrap().parent = Some("c".into());
    assert!(
        WorkspaceIntegrity::validate(&cycle).is_err(),
        "parent cycle must be rejected"
    );

    let mut missing_parent = valid.clone();
    missing_parent.page_mut("c").unwrap().parent = Some("missing".into());
    assert!(WorkspaceIntegrity::validate(&missing_parent).is_err());

    let mut missing_marker = valid.clone();
    missing_marker.page_mut("p").unwrap().blocks.clear();
    assert!(
        WorkspaceIntegrity::validate(&missing_marker).is_ok(),
        "missing optional subpage marker is normalized separately"
    );
    missing_marker
        .page_mut("p")
        .unwrap()
        .append_subpage("missing");
    assert!(
        WorkspaceIntegrity::validate(&missing_marker).is_err(),
        "ChildPage marker to a missing page must be rejected"
    );
}

#[test]
fn shared_integrity_validator_rejects_duplicate_page_ids() {
    use ion_of_notes::model::WorkspaceIntegrity;
    let mut workspace = Workspace::new("duplicates");
    workspace.add_page(Page::new("a", "A", "")).unwrap();
    workspace.pages.push(Page::new("a", "A again", ""));
    assert!(WorkspaceIntegrity::validate(&workspace).is_err());
}

#[test]
fn shared_editing_cycle_keeps_conflicts_and_recovery_absorbing_until_resolved() {
    use ion_of_notes::model::{EditingCycle, EditingPhase};
    let mut cycle = EditingCycle::new();
    assert_eq!(cycle.phase(), EditingPhase::Clean);
    assert!(cycle.autosave_allowed());

    cycle.observe_draft(true);
    assert_eq!(cycle.phase(), EditingPhase::Dirty);
    cycle.record_conflicts(1);
    assert_eq!(cycle.phase(), EditingPhase::Conflicted);
    assert!(!cycle.autosave_allowed());
    assert!(!cycle.begin_save());

    // Repeated confirmation with no new conflict list must not clear it.
    cycle.observe_draft(true);
    assert_eq!(cycle.phase(), EditingPhase::Conflicted);
    cycle.record_conflicts(0);
    assert_eq!(cycle.phase(), EditingPhase::Conflicted);

    cycle.resolve_conflicts(true);
    assert_eq!(cycle.phase(), EditingPhase::Dirty);
    assert!(cycle.autosave_allowed());
    assert!(cycle.begin_save());
    assert_eq!(cycle.phase(), EditingPhase::Saving);
    cycle.confirmation_pending();
    assert_eq!(cycle.phase(), EditingPhase::ConfirmationPending);
    cycle.confirm_saved(false);
    assert_eq!(cycle.phase(), EditingPhase::Clean);

    cycle.observe_draft(true);
    cycle.require_recovery();
    assert!(!cycle.autosave_allowed());
    cycle.observe_draft(false);
    assert_eq!(cycle.phase(), EditingPhase::RecoveryRequired);
    cycle.recovery_completed(true);
    assert_eq!(cycle.phase(), EditingPhase::Dirty);

    cycle.record_conflicts(2);
    cycle.switch_session(false);
    assert_eq!(cycle.phase(), EditingPhase::Clean);
    assert_eq!(cycle.conflict_count(), 0);
}

#[test]
fn typed_conflict_projection_reports_field_specific_values_and_copy_capability() {
    use ion_of_notes::model::{ConflictPolicy, ConflictTarget, WorkspaceConflict};
    let mut base = Workspace::seed("typed conflict projection");
    base.page_mut("p-home").unwrap().icon = "icon:star".into();
    base.page_mut("p-home").unwrap().parent = Some("p-start".into());
    base.settings.landing_page = Some("p-home".into());
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().icon = "icon:heart".into();
    local.settings.landing_page = Some("p-start".into());
    let mut remote = base.clone();
    remote.page_mut("p-home").unwrap().icon = "icon:moon".into();
    remote.page_mut("p-home").unwrap().title = "Remote title".into();
    remote.page_mut("p-home").unwrap().parent = None;
    remote.settings.landing_page = Some("p-notes".into());
    remote.bump_version();

    let icon = WorkspaceConflict {
        resource: "page.p-home".into(),
        field: "icon".into(),
    };
    assert_eq!(icon.target(), ConflictTarget::PageIcon("p-home".into()));
    let (left, right) = icon.comparison_values(&local, &remote);
    assert_eq!((left.as_str(), right.as_str()), ("icon:heart", "icon:moon"));

    let title = WorkspaceConflict {
        resource: "page.p-home".into(),
        field: "title".into(),
    };
    let (left, right) = title.comparison_values(&local, &remote);
    assert_eq!(left, "Home");
    assert_eq!(right, "Remote title");

    let parent = WorkspaceConflict {
        resource: "page.p-home".into(),
        field: "parent".into(),
    };
    assert_eq!(parent.target(), ConflictTarget::PageParent("p-home".into()));
    let (left, right) = parent.comparison_values(&local, &remote);
    assert_eq!(
        (left.as_str(), right.as_str()),
        ("Getting Started", "(root)")
    );

    let settings = WorkspaceConflict {
        resource: "workspace".into(),
        field: "settings".into(),
    };
    assert_eq!(settings.target(), ConflictTarget::WorkspaceSettings);
    let (left, right) = settings.comparison_values(&local, &remote);
    assert!(left.contains("landing_page") && right.contains("landing_page"));
    assert_ne!(left, right);

    let collection = WorkspaceConflict {
        resource: "workspace.comments".into(),
        field: "comment-1".into(),
    };
    assert!(matches!(
        collection.target(),
        ConflictTarget::WorkspaceCollection {
            resource: _,
            key,
            deleted: false
        } if key == "comment-1"
    ));
    assert!(
        !ConflictPolicy::save_as_copy_supported(std::slice::from_ref(&settings), &local),
        "workspace settings conflict has no page copy"
    );
    assert!(
        ConflictPolicy::save_as_copy_supported(std::slice::from_ref(&icon), &local),
        "page field conflict can preserve local page as copy"
    );

    let block = WorkspaceConflict {
        resource: "page.p-home".into(),
        field: "block.h1".into(),
    };
    assert!(matches!(
        block.target(),
        ConflictTarget::PageBlock {
            page_id,
            block_id,
            deleted: false
        } if page_id == "p-home" && block_id == "h1"
    ));
}
