//! Tests for the UI's public visual helpers (public API only).

mod common;

fn desktop_preview(
    workspace: Workspace,
    height: f32,
) -> (
    egui::Context,
    impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
) {
    let (ctx, render, _) = desktop_preview_with_catalog(workspace, height, None);
    (ctx, render)
}

fn desktop_preview_with_catalog(
    workspace: Workspace,
    height: f32,
    catalog: Option<ion_of_notes::model::WorkspaceCatalog>,
) -> (
    egui::Context,
    impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    std::rc::Rc<std::cell::RefCell<ion_of_notes::ui::IonOfNotesApp>>,
) {
    desktop_preview_at(workspace, egui::vec2(1320.0, height), catalog)
}

fn desktop_preview_at(
    workspace: Workspace,
    size: egui::Vec2,
    catalog: Option<ion_of_notes::model::WorkspaceCatalog>,
) -> (
    egui::Context,
    impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    std::rc::Rc<std::cell::RefCell<ion_of_notes::ui::IonOfNotesApp>>,
) {
    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(workspace.clone()),
    )));
    desktop_test_frame(workspace, size, catalog, client, true)
}

fn desktop_test_frame(
    workspace: Workspace,
    size: egui::Vec2,
    catalog: Option<ion_of_notes::model::WorkspaceCatalog>,
    client: Client<ion_of_notes::app::DesktopApi>,
    preview: bool,
) -> (
    egui::Context,
    impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    std::rc::Rc<std::cell::RefCell<ion_of_notes::ui::IonOfNotesApp>>,
) {
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
        &creation,
        preview.then(Default::default),
        client,
        workspace,
        catalog,
        None,
    );
    let app = std::rc::Rc::new(std::cell::RefCell::new(app));
    let render_app = std::rc::Rc::clone(&app);
    let mut frame = eframe::Frame::_new_kittest();
    let render_ctx = ctx.clone();
    let render = move |events| {
        let mut output = render_ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut *render_app.borrow_mut(), ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    (ctx, render, app)
}

#[test]
fn page_header_aligns_the_ink_and_highlights_the_entire_share_control() {
    use egui::{Event, Rect, Shape};
    use egui_material_icons::icons;

    fn visit_shapes<'a>(shape: &'a Shape, output: &mut Vec<&'a Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| visit_shapes(shape, output)),
            _ => output.push(shape),
        }
    }

    let mut workspace = Workspace::seed("Header sample");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.settings.icon = "W".into();
    let page = workspace.page_mut("p-home").unwrap();
    page.title = "Page sample".into();
    page.icon = "P".into();
    let (_, mut render) = desktop_preview(workspace, 930.0);
    let _ = render(vec![]);
    let output = render(vec![]);
    let mut shapes = Vec::new();
    output
        .shapes
        .iter()
        .for_each(|shape| visit_shapes(&shape.shape, &mut shapes));
    let ink = |label: &str, right: bool| -> Rect {
        shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))
                }
                _ => None,
            })
            .find(|rect| {
                (36.0..72.0).contains(&rect.center().y) && (rect.center().x > 900.0) == right
            })
            .unwrap_or_else(|| panic!("missing header glyph {label}"))
    };
    let crumbs = [
        ink("W", false),
        ink("Header sample", false),
        ink("P", false),
        ink("Page sample", false),
    ];
    assert!(!shapes.iter().any(|shape| matches!(shape, Shape::Text(text)
        if text.galley.text() == icons::ICON_CHEVRON_RIGHT.codepoint
            && (36.0..72.0).contains(&(text.pos.y + text.galley.mesh_bounds.center().y))
            && (250.0..900.0).contains(&text.pos.x))));
    let share = ink(&ion_of_notes::i18n::t("share"), true);
    let share_icon = ink(icons::ICON_IOS_SHARE.codepoint, true);
    let actions = [
        ink(icons::ICON_LINK.codepoint, true),
        ink(icons::ICON_STAR.codepoint, true),
        ink(icons::ICON_MORE_HORIZ.codepoint, true),
    ];
    let y = crumbs[0].center().y;
    for rect in crumbs.into_iter().chain([share, share_icon]).chain(actions) {
        assert!((rect.center().y - y).abs() <= 0.75, "{rect:?} vs {y}");
    }
    let divider = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::LineSegment {
                points: [start, end],
                ..
            } if end.x - start.x > 600.0 && start.y > y && start.y == end.y => Some(start.y),
            _ => None,
        })
        .min_by(f32::total_cmp)
        .expect("bottom edge of page bar");
    assert!(
        ((divider - y) - 18.0).abs() <= 1.0,
        "header center {y}, divider {divider}"
    );
    for pair in actions.windows(2) {
        assert!(pair[1].center().x - pair[0].center().x >= 34.0);
    }

    let hovered = render(vec![Event::PointerMoved(share.center())]);
    let mut shapes = Vec::new();
    hovered
        .shapes
        .iter()
        .for_each(|shape| visit_shapes(&shape.shape, &mut shapes));
    assert!(shapes.iter().any(|shape| matches!(
        shape, Shape::Rect(background)
            if background.fill == Palette::for_theme(true).hover
                && background.rect.contains_rect(share.union(share_icon))
    )));
}

fn text_shape<'a>(
    shapes: impl Iterator<Item = &'a egui::Shape>,
    text: &str,
) -> Option<&'a egui::epaint::TextShape> {
    for shape in shapes {
        match shape {
            egui::Shape::Text(candidate) if candidate.galley.text() == text => {
                return Some(candidate);
            }
            egui::Shape::Vec(children) => {
                if let Some(candidate) = text_shape(children.iter(), text) {
                    return Some(candidate);
                }
            }
            _ => {}
        }
    }
    None
}

fn frame_bounds(output: &egui::FullOutput, point: egui::Pos2) -> egui::Rect {
    use egui::Shape;
    fn find(shape: &Shape, point: egui::Pos2) -> Option<egui::Rect> {
        match shape {
            Shape::Rect(frame)
                if frame.stroke.width > 0.0
                    && frame.rect.width() > 160.0
                    && frame.rect.contains(point) =>
            {
                Some(frame.rect)
            }
            Shape::Vec(shapes) => shapes
                .iter()
                .filter_map(|shape| find(shape, point))
                .min_by(|a, b| a.area().total_cmp(&b.area())),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .filter_map(|item| find(&item.shape, point))
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("visible toolbar or submenu frame")
}

#[test]
fn short_selection_menu_stays_next_to_the_toolbar_above_or_below() {
    assert_short_selection_menu_gap(530.0, false);
    assert_short_selection_menu_gap(930.0, true);
}

fn assert_short_selection_menu_gap(height: f32, opens_below: bool) {
    use egui::{Event, Modifiers, PointerButton};
    let mut workspace = Workspace::seed("compact toolbar menu");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().blocks = vec![Block::new(
        "only",
        BlockKind::Paragraph,
        "Select an example phrase",
    )];
    let (_, mut render) = desktop_preview(workspace, height);
    let _ = render(vec![]);
    let before = render(vec![]);
    let text = text_shape(
        before.shapes.iter().map(|item| &item.shape),
        "Select an example phrase",
    )
    .unwrap();
    let point = |offset| {
        text.pos
            + text
                .galley
                .pos_from_cursor(egui::text::CCursor::new(offset))
                .center()
                .to_vec2()
    };
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let _ = render(vec![Event::PointerMoved(point(2)), click(point(2), true)]);
    let _ = render(vec![Event::PointerMoved(point(15))]);
    let _ = render(vec![click(point(15), false)]);
    let _ = render(vec![]);
    let toolbar = render(vec![]);
    let label = text_shape(toolbar.shapes.iter().map(|item| &item.shape), "Text").unwrap();
    let toolbar_rect = frame_bounds(
        &toolbar,
        label.pos + label.galley.mesh_bounds.center().to_vec2(),
    );
    let more_button = egui::pos2(toolbar_rect.right() - 16.0, toolbar_rect.center().y);
    let _ = render(vec![
        Event::PointerMoved(more_button),
        click(more_button, true),
    ]);
    let _ = render(vec![click(more_button, false)]);
    let _ = render(vec![]);
    let menu = render(vec![]);
    let label = text_shape(menu.shapes.iter().map(|item| &item.shape), "Delete block").unwrap();
    let menu_rect = frame_bounds(
        &menu,
        label.pos + label.galley.mesh_bounds.center().to_vec2(),
    );
    let gap = if opens_below {
        menu_rect.top() - toolbar_rect.bottom()
    } else {
        toolbar_rect.top() - menu_rect.bottom()
    };
    assert!(
        (4.0..=8.0).contains(&gap),
        "submenu gap {gap}, panel {menu_rect:?}, toolbar {toolbar_rect:?}"
    );
    assert!((menu_rect.right() - toolbar_rect.right()).abs() <= 1.0);
}

#[test]
fn desktop_drag_highlights_and_cuts_only_the_text_between_its_carets() {
    use egui::{Event, Modifiers, PointerButton, Shape};

    fn has_selection_edge(shape: &Shape, color: egui::Color32, x: f32, left: bool) -> bool {
        match shape {
            Shape::Rect(highlight) if highlight.fill == color => {
                let edge = if left {
                    highlight.rect.left()
                } else {
                    highlight.rect.right()
                };
                (edge - x).abs() < 1.0
            }
            Shape::Vec(shapes) => shapes
                .iter()
                .any(|shape| has_selection_edge(shape, color, x, left)),
            _ => false,
        }
    }

    let mut workspace = Workspace::seed("drag selection");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().blocks = vec![
        Block::new("first", BlockKind::Heading2, "Projeto início"),
        Block::new("second", BlockKind::Callout, "ação intermediária"),
        Block::new("last", BlockKind::Paragraph, "até aqui, depois não"),
    ];
    let (ctx, mut render) = desktop_preview(workspace, 930.0);
    let _ = render(vec![]);
    let before = render(vec![]);
    let caret = |text, offset| {
        let layout = text_shape(before.shapes.iter().map(|item| &item.shape), text).unwrap();
        layout.pos
            + layout
                .galley
                .pos_from_cursor(egui::text::CCursor::new(offset))
                .center()
                .to_vec2()
    };
    let start = caret("Projeto início", 3);
    let end = caret("até aqui, depois não", 8);
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let _ = render(vec![Event::PointerMoved(start), click(start, true)]);
    let _ = render(vec![Event::PointerMoved(end)]);
    let painted = render(vec![click(end, false)]);
    let color = ctx.style_of(ctx.theme()).visuals.selection.bg_fill;
    assert!(painted.shapes.iter().any(|shape| has_selection_edge(
        &shape.shape,
        color,
        start.x,
        true
    )));
    assert!(painted.shapes.iter().any(|shape| has_selection_edge(
        &shape.shape,
        color,
        end.x,
        false
    )));
    let output = render(vec![Event::Copy]);
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(
                command, egui::OutputCommand::CopyText(text)
                    if text == "jeto início\nação intermediária\naté aqui"
            )),
        "{:?}",
        output.platform_output.commands
    );

    let toolbar = render(vec![]);
    let type_control = text_shape(toolbar.shapes.iter().map(|item| &item.shape), "Mixed").unwrap();
    let type_button = type_control.pos + type_control.galley.mesh_bounds.center().to_vec2();
    let _ = render(vec![
        Event::PointerMoved(type_button),
        click(type_button, true),
    ]);
    let _ = render(vec![click(type_button, false)]);
    let _ = render(vec![]);
    let menu = render(vec![]);
    let heading = text_shape(menu.shapes.iter().map(|item| &item.shape), "Heading 1").unwrap();
    assert!(
        heading.pos.x >= type_control.pos.x,
        "the menu should stay on the right"
    );
    let toolbar_rect = frame_bounds(&toolbar, type_button);
    let menu_rect = frame_bounds(
        &menu,
        heading.pos + heading.galley.mesh_bounds.center().to_vec2(),
    );
    let gap =
        (toolbar_rect.top() - menu_rect.bottom()).max(menu_rect.top() - toolbar_rect.bottom());
    assert!(
        (4.0..=8.0).contains(&gap),
        "submenu gap {gap}, panel {menu_rect:?}, toolbar {toolbar_rect:?}"
    );
    assert!((menu_rect.right() - toolbar_rect.right()).abs() <= 1.0);

    let _ = render(vec![Event::PointerMoved(end), click(end, true)]);
    let _ = render(vec![Event::PointerMoved(start), click(start, false)]);
    let cut = render(vec![Event::Cut]);
    assert!(
        cut.platform_output.commands.iter().any(|command| matches!(
            command, egui::OutputCommand::CopyText(text)
                if text == "jeto início\nação intermediária\naté aqui"
        )),
        "{:?}",
        cut.platform_output.commands
    );
    let after = render(vec![]);
    let shapes = || after.shapes.iter().map(|item| &item.shape);
    assert!(text_shape(shapes(), "Pro").is_some());
    assert!(text_shape(shapes(), ", depois não").is_some());
    assert!(text_shape(shapes(), "ação intermediária").is_none());
}

#[test]
fn deleting_selected_characters_preserves_unselected_rich_text() {
    use ion_of_notes::model::{Annotations, Mention};
    use ion_of_notes::ui::delete_block_text_range;
    let mut block = Block::new("note", BlockKind::Paragraph, "Olá @Ana");
    let mention = RichText::Mention {
        mention: Mention::User { id: "ana".into() },
        annotations: Annotations::default(),
        plain_text: "@Ana".into(),
        href: None,
    };
    block.rich_text = vec![
        RichText::with_link("Olá ", "https://example.com"),
        mention.clone(),
    ];
    delete_block_text_range(&mut block, 1..3);
    assert_eq!(block.text, "O @Ana");
    assert_eq!(block.rich_text[0].link(), Some("https://example.com"));
    assert_eq!(block.rich_text[1], mention);
}

#[test]
fn cross_block_text_selection_keeps_character_endpoints_in_both_directions() {
    use ion_of_notes::ui::block_text_ranges;
    let blocks = [
        Block::new("title", BlockKind::Heading2, "Projeto"),
        Block::new("body", BlockKind::Paragraph, "ação intermediária"),
        Block::new("last", BlockKind::Paragraph, "até aqui, depois não"),
    ];
    let forward = block_text_ranges(&blocks, ("title", 3), ("last", 8));
    let reverse = block_text_ranges(&blocks, ("last", 8), ("title", 3));
    assert_eq!(forward, [(0, 3..7), (1, 0..18), (2, 0..8)]);
    assert_eq!(reverse, forward);
    let slices: Vec<String> = forward
        .iter()
        .map(|(index, range)| {
            blocks[*index]
                .text
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect()
        })
        .collect();
    assert_eq!(slices, ["jeto", "ação intermediária", "até aqui"]);
    assert_eq!(
        block_text_ranges(&blocks, ("title", 4), ("title", 2)),
        [(0, 2..4)]
    );
}

#[test]
fn selection_toolbar_prefers_the_right_gutter_then_below_the_document_edge() {
    use egui::{Rect, pos2, vec2};
    use ion_of_notes::ui::block_toolbar_position;
    let viewport = Rect::from_min_max(pos2(230.0, 80.0), pos2(1200.0, 720.0));
    let selection = Rect::from_min_max(pos2(400.0, 180.0), pos2(640.0, 380.0));
    let toolbar = vec2(292.0, 36.0);
    let side = block_toolbar_position(selection, 860.0, viewport, toolbar);
    assert!(side.x > 860.0);
    assert_eq!(side.y, selection.top());

    let below = block_toolbar_position(selection, 1110.0, viewport, toolbar);
    assert_eq!(below.x + toolbar.x, 1110.0);
    assert!(below.y > selection.bottom());

    let near_bottom = Rect::from_min_max(pos2(400.0, 600.0), pos2(640.0, 707.0));
    let above = block_toolbar_position(near_bottom, 1110.0, viewport, toolbar);
    assert!(above.y + toolbar.y < near_bottom.top());

    let overflowing = Rect::from_min_max(pos2(400.0, 42.0), pos2(1110.0, 900.0));
    let pinned = block_toolbar_position(overflowing, 1110.0, viewport, toolbar);
    assert!(viewport.contains_rect(Rect::from_min_size(pinned, toolbar)));
    assert_eq!(pinned.x + toolbar.x, 1110.0);
}

#[test]
fn custom_window_has_room_to_resize_edges_and_corners() {
    use egui::{Rect, ResizeDirection, pos2};
    use ion_of_notes::ui::window_resize_direction;
    let bounds = Rect::from_min_max(pos2(10.0, 20.0), pos2(810.0, 620.0));
    assert_eq!(
        window_resize_direction(bounds, pos2(17.0, 250.0)),
        Some(ResizeDirection::West)
    );
    assert_eq!(
        window_resize_direction(bounds, pos2(803.0, 33.0)),
        Some(ResizeDirection::NorthEast)
    );
    assert_eq!(
        window_resize_direction(bounds, pos2(410.0, 613.0)),
        Some(ResizeDirection::South)
    );
    assert_eq!(window_resize_direction(bounds, pos2(410.0, 28.5)), None);
    assert_eq!(window_resize_direction(bounds, pos2(9.0, 250.0)), None);
}

#[test]
fn window_controls_touch_the_top_and_right_edges_of_the_title_bar() {
    use egui::{Rect, pos2};
    use ion_of_notes::ui::window_controls_rect;
    let wide = Rect::from_min_max(pos2(0.0, 0.0), pos2(1280.0, 36.0));
    let narrow = Rect::from_min_max(pos2(10.0, 5.0), pos2(700.0, 41.0));
    let controls = window_controls_rect(wide);
    assert_eq!(controls.right_top(), wide.right_top());
    assert_eq!(window_controls_rect(narrow).right_top(), narrow.right_top());
    assert_eq!(window_controls_rect(narrow).size(), controls.size());
}

#[test]
fn title_bar_clicks_dispatch_once_and_drag_starts_only_in_empty_space() {
    use egui::{Event, PointerButton, Pos2, Rect, ViewportCommand, ViewportId, pos2};

    let size = egui::vec2(1320.0, 760.0);
    let (ctx, mut render, app) = desktop_preview_at(Workspace::seed("Chrome test"), size, None);
    render(vec![]);
    let controls = ion_of_notes::ui::window_controls_rect(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(size.x, 36.0),
    ));
    let minimize = pos2(
        controls.left() + controls.width() / 6.0,
        controls.center().y,
    );
    let pointer = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(minimize)]);
    let down = render(vec![pointer(minimize, true)]);
    assert!(
        !down.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::StartDrag)
    );
    let up = render(vec![pointer(minimize, false)]);
    let commands = &up.viewport_output[&ViewportId::ROOT].commands;
    assert_eq!(
        commands
            .iter()
            .filter(|command| **command == ViewportCommand::Minimized(true))
            .count(),
        1
    );

    let gap = pos2(1000.0, controls.center().y);
    render(vec![Event::PointerMoved(gap)]);
    let down = render(vec![pointer(gap, true)]);
    assert!(
        down.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::StartDrag)
    );
    render(vec![pointer(gap, false)]);

    let edge = pos2(gap.x, 2.0);
    render(vec![Event::PointerMoved(edge)]);
    let resize = render(vec![pointer(edge, true)]);
    let commands = &resize.viewport_output[&ViewportId::ROOT].commands;
    assert!(commands.contains(&ViewportCommand::BeginResize(egui::ResizeDirection::North)));
    assert!(!commands.contains(&ViewportCommand::StartDrag));
    render(vec![pointer(edge, false)]);

    let visible = render(vec![]);
    let add = egui_material_icons::icons::ICON_ADD.codepoint.to_string();
    let plus = visible
        .shapes
        .iter()
        .find_map(|shape| {
            let text = text_shape(std::iter::once(&shape.shape), &add)?;
            let center = text.pos + text.galley.rect.center().to_vec2();
            (center.y < controls.bottom()).then_some(center)
        })
        .expect("new tab control");
    render(vec![Event::PointerMoved(plus)]);
    let down = render(vec![pointer(plus, true)]);
    assert!(
        !down.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::StartDrag)
    );
    render(vec![pointer(plus, false)]);
    assert!(
        app.borrow()
            .accessibility_tree(ctx.content_rect(), 1.0)
            .nodes
            .iter()
            .any(|(_, node)| node.role() == egui::accesskit::Role::Dialog
                && node.label() == Some("New tab"))
    );
}

#[test]
fn breadcrumb_chips_follow_proportional_text_and_share_a_centerline() {
    let ctx = egui::Context::default();
    let palette = Palette::for_theme(true);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.horizontal_centered(|ui| {
            let narrow = ion_of_notes::ui::breadcrumb_chip(ui, "", "iiiiii", &palette);
            let wide = ion_of_notes::ui::breadcrumb_chip(ui, "", "WWWWWW", &palette);
            assert!(narrow.rect.width() + 10.0 < wide.rect.width());
            assert_eq!(narrow.rect.center().y, wide.rect.center().y);
        });
    });
    output.textures_delta.clear();
}

#[test]
fn block_drag_selects_the_contiguous_range_in_either_direction() {
    use ion_of_notes::ui::block_drag_range;
    let page = ["one", "two", "three", "four"];
    assert_eq!(block_drag_range(page, "one", "four"), Some(0..=3));
    assert_eq!(block_drag_range(page, "four", "one"), Some(0..=3));
    assert_eq!(block_drag_range(page, "four", "three"), Some(2..=3));
    assert_eq!(block_drag_range(page, "two", "missing"), None);
}

#[test]
fn idle_prose_block_paints_spelling_marks_without_focus_or_hover() {
    use egui::{Color32, Context, RawInput, TextEdit};
    use ion_of_notes::spelling::SpellChecker;
    use std::sync::Arc;

    let mut checker = SpellChecker::default();
    checker.add("SET UTF-8\n", "1\nhello\n").unwrap();
    let checker = Arc::new(checker);
    let mut text = String::from("hello helllo");
    let ctx = Context::default();
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        let mut edit = TextEdit::singleline(&mut text).show(ui);
        assert!(!edit.response.has_focus());
        assert!(!edit.response.hovered());
        ion_of_notes::ui::mark_and_suggest(ui, &mut edit, &mut text, &checker, Color32::RED, true);
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|shape| {
        matches!(shape.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == Color32::RED)
    }));
}

#[test]
fn spelling_marks_paint_inside_the_visible_text_clip() {
    use egui::{Color32, Context, RawInput, TextEdit};
    use ion_of_notes::spelling::SpellChecker;
    use std::sync::Arc;

    let mut checker = SpellChecker::default();
    checker.add("SET UTF-8\n", "1\nhello\n").unwrap();
    let checker = Arc::new(checker);
    let mut text = String::from("helllo wrld");
    let ctx = Context::default();
    let clip = std::cell::Cell::new(egui::Rect::NOTHING);
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        let mut edit = TextEdit::multiline(&mut text)
            .frame(egui::Frame::NONE)
            .desired_width(400.0)
            .desired_rows(1)
            .show(ui);
        clip.set(edit.text_clip_rect);
        ion_of_notes::ui::mark_and_suggest(ui, &mut edit, &mut text, &checker, Color32::RED, true);
    });
    output.textures_delta.clear();
    let clip = clip.get();
    let marks: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == Color32::RED => {
                Some(*points)
            }
            _ => None,
        })
        .collect();
    assert_eq!(marks.len(), 2, "both misspelled words should be underlined");
    for points in marks {
        let y = points[0].y;
        assert!(
            y > clip.top() && y < clip.bottom() - 0.5,
            "spelling mark at {y} is clipped by the text clip rect {clip:?}"
        );
    }
}

use ion_of_notes::client::Client;
use ion_of_notes::model::{
    Block, BlockKind, BlockReaction, Comment, CommentAnchor, CommentDisplayName, CommentDto,
    CommentInput, CommentRange, NumberFormat, Page, PageDiff, ParentDto, RichText, TimeFormat,
    UserRef, Workspace,
};
use ion_of_notes::server::realtime::Awareness;
use ion_of_notes::server::{
    ApiRequest, ApiResponse, CollabTransport, Envelope, Method, RequestTransport, WorkspaceServer,
};
use ion_of_notes::ui::{
    BlockFormat, CommentCache, EMOJI, EmojiCategory, ICONS, InlineAction, SelectAllStage,
    UndoCapture, UndoEntry, app_bar_left_width, backspace_target, block_has_format,
    block_outside_viewport, build_page_comments, catalog_matches, category_for, clear_text_format,
    comment_counts, comment_marks_by_block, comment_ranges_by_block, common_kind, drop_index,
    emoji_variants, estimate_block_height, extension_allowed, frame_may_mutate, index_cursors,
    inline_action, inline_comment_input, inline_threads, mark_text_equation, ordered_comments,
    page_comment_views, page_icon_letter, search_page_matches, select_all_stage, selection_rects,
    set_text_color, set_text_link, split_index, text_color, text_has_format, text_has_link,
    text_is_equation, toggle_block_format, toggle_block_reaction, toggle_text_format,
    toggle_user_reaction, turn_into_kinds, validate_bytes, visible_tree_rows, warmup_batch,
};
use ion_of_notes::ui::{
    CommitPlan, Palette, PeekMode, PendingEdits, SearchCache, block_menu_options, execute_plan,
    format_number, format_timestamp, is_valid_email, member_name_from_email, pages_for_view,
    parse_invite_emails, plan_for, rows_for, section_matches, settings_matches, status_color,
    visible_rows,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[test]
fn avif_import_normalizes_to_webp() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    // A red 2 by 2 image encoded with ImageMagick.
    let bytes = STANDARD
        .decode(concat!(
            "AAAAHGZ0eXBhdmlmAAAAAG1pZjFhdmlmbWlhZgAAANZtZXRhAAAAAAAAACFoZGxyAAAAAAAA",
            "AABwaWN0AAAAAAAAAAAAAAAAAAAAACJpbG9jAAAAAERAAAEAAQAAAAAA+gABAAAAAAAAACgA",
            "AAAjaWluZgAAAAAAAQAAABVpbmZlAgAAAAABAABhdjAxAAAAAA5waXRtAAAAAAABAAAAVmlw",
            "cnAAAAA4aXBjbwAAAAxhdjFDgUBsAAAAABRpc3BlAAAAAAAAAAIAAAACAAAAEHBpeGkAAAAA",
            "AwwMDAAAABZpcG1hAAAAAAAAAAEAAQOBAgMAAAAwbWRhdBIACghYADa0BDQbhDIaGUeHhiGJ",
            "pppmgAAAkD+bDGFLK02PUUVOpCA="
        ))
        .unwrap();
    let image = validate_bytes(&bytes, 256).expect("valid AVIF");
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(image.mime, "image/webp");
    assert!(image.data.starts_with(b"RIFF"));
    assert_eq!(&image.data[8..12], b"WEBP");
}

#[test]
fn localization_formats_follow_the_selected_zone_and_reference_date() {
    use ion_of_notes::ui::{DateStyle, DisplayTimeZone, format_timestamp_at};
    let reference = "2026-07-01T07:00:00Z".parse().unwrap();
    let zone = DisplayTimeZone::Named("America/Los_Angeles".into());
    let render = |value, style| {
        format_timestamp_at(value, TimeFormat::Hour24, style, zone.clone(), reference)
    };
    assert_eq!(
        render("2026-07-01T06:30:00Z", DateStyle::DayMonthYear),
        "30/06/2026 23:30"
    );
    assert_eq!(
        render("2026-01-12T06:30:00Z", DateStyle::YearMonthDay),
        "2026/01/11 22:30"
    );
    assert_eq!(
        render("2026-07-01T06:30:00Z", DateStyle::Relative),
        "Yesterday 23:30"
    );
}

#[test]
fn personal_settings_center_actions_and_space_the_profile_form() {
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let (client, workspace, _) = ion_of_notes::app::fallback_desktop();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
    app.open_server_login("http://localhost".into());
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |width, events| {
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 860.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                let mut ui = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::unique("settings_layout_test"),
                    egui::UiBuilder::new().max_rect(ctx.content_rect()),
                );
                eframe::App::ui(&mut app, &mut ui, &mut frame);
            },
        );
        output.textures_delta.clear();
        output
    };
    let labels = |output: &egui::FullOutput, text: &str| {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    Some(shape.galley.rect.translate(shape.pos.to_vec2()))
                }
                _ => None,
            })
            .max_by(|left, right| left.left().total_cmp(&right.left()))
            .unwrap_or_else(|| panic!("settings text {text:?} was not drawn"))
    };

    let click = |position, pressed| {
        vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    render(820.0, vec![]);
    let output = render(820.0, vec![]);
    let row = labels(&output, "Workspace Owner").center();
    for pressed in [true, false] {
        render(820.0, click(row, pressed));
    }
    let output = render(820.0, vec![]);
    let title = labels(&output, "Delete my account");
    let description = labels(&output, "Sign in to manage a server account.");
    let action = labels(&output, "Delete account…");
    let midpoint = title.union(description).center().y;
    assert!(
        (action.center().y - midpoint).abs() <= 2.0,
        "delete action center {} should be near text center {midpoint}",
        action.center().y,
    );

    let label = labels(&output, "Preferred name");
    let name = labels(&output, "Workspace Owner");
    let avatar = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if (circle.radius - 23.0).abs() < 0.5 && circle.center.x < label.left() =>
            {
                Some(circle)
            }
            _ => None,
        })
        .expect("profile avatar");
    assert!(label.left() - (avatar.center.x + avatar.radius) >= 12.0);
    assert!((avatar.center.y - label.union(name).center().y).abs() <= 3.0);
    assert!(name.top() - label.bottom() >= 8.0);
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Choose photo?"
    )));

    let notifications = labels(&output, "Notifications").center();
    for pressed in [true, false] {
        render(820.0, click(notifications, pressed));
    }
    let desktop_alert = rows_for("Notifications")
        .iter()
        .find(|row| row.id == "push_comments")
        .unwrap();
    for width in [820.0, 1290.0] {
        let output = render(width, vec![]);
        let title = labels(&output, desktop_alert.title);
        let description = labels(&output, desktop_alert.description);
        if width == 820.0 {
            assert!(description.height() > title.height() * 1.5);
        }
        let text = title.union(description);
        let switch = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(shape)
                    if (shape.rect.width() - 32.0).abs() < 1.0
                        && (shape.rect.height() - 18.0).abs() < 1.0
                        && shape.rect.left() > text.right()
                        && text.y_range().contains(shape.rect.center().y) =>
                {
                    Some(shape.rect)
                }
                _ => None,
            })
            .expect("desktop alert switch");
        assert!((switch.center().y - text.center().y).abs() <= 2.0);
    }
}

#[test]
fn remote_selection_rects_follow_wrapped_rows() {
    let context = egui::Context::default();
    let mut rects = Vec::new();
    let mut output = context.run_pass(egui::RawInput::default(), |ctx| {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout(
                "a long line that wraps across several rows in a narrow column".to_owned(),
                egui::FontId::proportional(14.0),
                egui::Color32::BLACK,
                80.0,
            )
        });
        let end = galley.job.text.chars().count();
        rects = selection_rects(&galley, 0, end);
        assert!(selection_rects(&galley, 4, 4).is_empty());
    });
    output.textures_delta.clear();
    assert!(rects.len() > 1, "the text must wrap");
    assert!(
        rects[1].top() > rects[0].top(),
        "the second row starts below the first"
    );
    assert!(rects.iter().all(|rect| rect.width() > 0.0));
}

#[test]
fn inline_threads_group_anchored_comments_by_discussion() {
    let mut workspace = Workspace::seed("inline-threads");
    let comment = |id: &str, created_at: &str, text: &str| CommentDto {
        object: "comment".to_string(),
        id: id.to_string(),
        parent: ParentDto::Block {
            block_id: "h2".to_string(),
        },
        discussion_id: "discussion-1".to_string(),
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "h2".to_string(),
            start: 0,
            end: 4,
            ranges: Vec::new(),
        }),
        created_time: created_at.to_string(),
        last_edited_time: created_at.to_string(),
        created_by: UserRef::new("m-owner"),
        rich_text: vec![RichText::text(text)],
        attachments: Vec::new(),
        display_name: None,
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: Vec::new(),
    };
    workspace
        .comments
        .push(comment("c2", "2026-11-24T10:02:00Z", "Second"));
    workspace
        .comments
        .push(comment("c1", "2026-11-24T10:01:00Z", "First"));
    let mut unanchored = comment("c3", "2026-11-24T10:03:00Z", "Page level");
    unanchored.anchor = None;
    workspace.comments.push(unanchored);

    let threads = inline_threads(&workspace, "p-home");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].discussion_id, "discussion-1");
    assert_eq!(threads[0].block_id, "h2");
    assert_eq!(threads[0].excerpt, "Over");
    assert_eq!(
        threads[0]
            .comments
            .iter()
            .map(|comment| comment.text.as_str())
            .collect::<Vec<_>>(),
        vec!["First", "Second"]
    );
    assert!(
        inline_threads(&workspace, "p-start").is_empty(),
        "comments stay scoped to their page"
    );
}

#[test]
fn inline_comment_input_anchors_the_whole_block() {
    let block = Block::new("h2", BlockKind::Heading1, "Overview");
    let input = inline_comment_input(&block, "Looks good");
    assert_eq!(
        input.parent,
        ParentDto::Block {
            block_id: "h2".to_string()
        }
    );
    assert_eq!(
        input.anchor,
        Some(CommentAnchor {
            block_id: "h2".to_string(),
            start: 0,
            end: 8,
            ranges: Vec::new(),
        })
    );
    assert_eq!(input.rich_text, vec![RichText::text("Looks good")]);
}

#[test]
fn ui_constants_are_declaration_only_and_even() {
    let source = include_str!("../src/ui/constants.rs");
    assert!(
        source.contains("//!"),
        "constants module needs a doc comment"
    );
    for forbidden in ["fn ", "struct ", "enum ", "impl "] {
        assert!(
            !source.contains(forbidden),
            "constants module must not contain `{forbidden}`"
        );
    }

    let required = [
        "SIDEBAR_CONTENT_PADDING",
        "ROW_HEIGHT",
        "ROW_RADIUS",
        "ICON_SIZE",
        "SECTION_GAP",
        "SIDEBAR_INVITE_GAP",
        "SETTINGS_RAIL_WIDTH",
        "BREADCRUMB_HEIGHT",
        "BLOCK_ROW_HEIGHT",
        "POPOVER_RADIUS",
        "FONT_BODY",
    ];
    for name in required {
        assert!(
            source.contains(&format!("const {name}:")),
            "missing shared metric {name}"
        );
    }

    for line in source.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("pub(crate) const ") else {
            continue;
        };
        let Some((declaration, value)) = rest.split_once('=') else {
            panic!("constant without a value: {line}");
        };
        let Some((name, kind)) = declaration.split_once(':') else {
            panic!("constant without a type: {line}");
        };
        let name = name.trim();
        if !matches!(kind.trim(), "f32" | "u8") {
            continue;
        }
        let value = value.trim().trim_end_matches(';').trim();
        if matches!(name, "STROKE_HAIRLINE" | "FONT_SMALL") {
            continue;
        }
        if let Ok(number) = value.parse::<f64>() {
            assert_eq!(
                number % 2.0,
                0.0,
                "{name} must use an even value, found {number}"
            );
        }
    }
}

#[test]
fn shared_sidebar_metrics_are_used_by_both_sidebars() {
    let main = include_str!("../src/ui/render/sidebar.rs");
    let settings = include_str!("../src/ui/dialogs/settings.rs");
    assert!(main.contains("SIDEBAR_CONTENT_PADDING"));
    assert!(settings.contains("SIDEBAR_CONTENT_PADDING"));
}

#[test]
fn picker_avatar_template_and_toolbar_metrics_are_shared() {
    let constants = include_str!("../src/ui/constants.rs");
    for name in [
        "PICKER_DIALOG_WIDTH",
        "PICKER_DIALOG_HEIGHT",
        "PICKER_DIALOG_PADDING",
        "PICKER_FILTER_HEIGHT",
        "PICKER_SHUFFLE_SIZE",
        "PICKER_SHUFFLE_GLYPH",
        "PICKER_CELL_WIDTH",
        "PICKER_CELL_HEIGHT",
        "PICKER_CELL_GAP",
        "PICKER_EMOJI_SIZE",
        "PICKER_ICON_INSET",
        "TEMPLATE_ICON_WELL",
        "TEMPLATE_ICON_SIZE",
        "AVATAR_SIZE",
        "AVATAR_RADIUS",
        "TOOLBAR_COLOR_PANEL_WIDTH",
        "TOOLBAR_COLOR_PANEL_HEIGHT",
        "TOOLBAR_LINK_PANEL_WIDTH",
        "TOOLBAR_LINK_PANEL_HEIGHT",
        "TOOLBAR_COMMENT_PANEL_WIDTH",
        "TOOLBAR_COMMENT_PANEL_HEIGHT",
        "TOOLBAR_MORE_PANEL_WIDTH",
        "TOOLBAR_MORE_PANEL_HEIGHT",
        "TOOLBAR_REACT_PANEL_WIDTH",
        "TOOLBAR_REACT_PANEL_HEIGHT",
        "TOOLBAR_REACT_GRID_HEIGHT",
        "WORKSPACE_DIALOG_WIDTH",
        "WORKSPACE_DIALOG_HEIGHT",
        "TEMPLATE_DIALOG_WIDTH",
        "TEMPLATE_DIALOG_HEIGHT",
        "HELP_DIALOG_WIDTH",
        "HELP_DIALOG_HEIGHT",
        "ONBOARDING_DIALOG_WIDTH",
        "ONBOARDING_DIALOG_HEIGHT",
        "PAGE_ACTIONS_WIDTH",
        "PAGE_ACTIONS_HEIGHT",
        "VERSION_DIALOG_WIDTH",
        "VERSION_DIALOG_HEIGHT",
        "SHARE_DIALOG_WIDTH",
        "SHARE_DIALOG_HEIGHT",
        "INBOX_WIDTH",
        "SETTINGS_FIELD_WIDTH",
        "DIALOG_PADDING",
        "DIALOG_WIDE_PADDING",
        "HELP_ROW_HEIGHT",
        "ONBOARDING_CHOICE_HEIGHT",
        "FONT_DIALOG_TITLE",
        "FONT_TEMPLATE_NAME",
        "FONT_ONBOARDING_ICON",
        "FONT_VERSION_TITLE",
        "LIBRARY_ROW_HEIGHT",
        "LIBRARY_COLUMN_GAP",
        "DATABASE_ROW_HEIGHT",
        "DATABASE_CELL_WIDTH_PAD",
        "DATABASE_CELL_MIN_WIDTH",
        "DATABASE_CELL_HEIGHT",
        "DATABASE_CHIP_INSET_X",
        "DATABASE_CHIP_INSET_Y",
        "DATABASE_COLUMN_GAP",
    ] {
        assert!(
            constants.contains(&format!("const {name}:")),
            "missing shared metric {name}"
        );
    }

    let page_icon = include_str!("../src/ui/page_icon.rs");
    let emoji = include_str!("../src/ui/emoji_picker.rs");
    let icon_picker = include_str!("../src/ui/icon_picker.rs");
    let templates = include_str!("../src/ui/dialogs/templates.rs");
    let sharing = include_str!("../src/ui/dialogs/sharing.rs");
    let widgets = include_str!("../src/ui/widgets.rs");
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    for (source, names) in [
        (
            page_icon,
            vec!["PICKER_DIALOG_WIDTH", "PICKER_SHUFFLE_SIZE"],
        ),
        (icon_picker, vec!["PICKER_ICON_INSET", "PICKER_CELL_WIDTH"]),
        (emoji, vec!["PICKER_EMOJI_SIZE"]),
        (templates, vec!["TEMPLATE_ICON_WELL", "TEMPLATE_ICON_SIZE"]),
        (sharing, vec!["AVATAR_SIZE"]),
        (
            widgets,
            vec!["picker_cell_width", "PICKER_CELL_HEIGHT", "AVATAR_RADIUS"],
        ),
        (
            toolbar,
            vec![
                "TOOLBAR_COLOR_PANEL_WIDTH",
                "TOOLBAR_LINK_PANEL_WIDTH",
                "TOOLBAR_COMMENT_PANEL_WIDTH",
                "TOOLBAR_REACT_PANEL_WIDTH",
            ],
        ),
    ] {
        for name in names {
            assert!(
                source.contains(name),
                "expected {name} in the owning module"
            );
        }
    }
    for forbidden in [
        "rect.shrink(7.0)",
        "FontId::proportional(19.0)",
        "Vec2::new(34.0, 30.0)",
        "Vec2::splat(28.0)",
        "panel_area(ctx, toolbar, 320.0",
    ] {
        assert!(
            !page_icon.contains(forbidden)
                && !emoji.contains(forbidden)
                && !templates.contains(forbidden)
                && !sharing.contains(forbidden)
                && !toolbar.contains(forbidden),
            "magic layout value still present: {forbidden}"
        );
    }
}

#[test]
fn toolbar_anchor_comes_from_the_text_not_the_toolbar_rect() {
    let page = include_str!("../src/ui/render/content/page.rs");
    let blocks = include_str!("../src/ui/render/content/blocks.rs");
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    assert!(
        blocks.contains("block_text_anchor"),
        "the block editor must publish the caret/selection anchor"
    );
    assert!(
        page.contains("block_text_anchor"),
        "the page must position the toolbar from the text anchor"
    );
    assert!(
        !page.contains("block_toolbar_anchor") && !toolbar.contains("block_toolbar_anchor"),
        "the toolbar must never anchor to its own previous rect"
    );
}

#[test]
fn sidebar_invite_card_has_a_gap_and_non_selectable_labels() {
    let source = include_str!("../src/ui/render/sidebar/footer.rs");
    let start = source
        .find("if ws.settings.sidebar_invite")
        .expect("invite card block");
    let card = &source[start..(start + 2200).min(source.len())];
    let card_inner = card.find("let card_inner").expect("card frame");
    assert!(
        card[..card_inner].contains("ui.add_space(SIDEBAR_INVITE_GAP)"),
        "the bottom-up card needs a gap before it"
    );
    assert_eq!(
        card.matches(".selectable(false)").count(),
        2,
        "both invite labels must ignore text selection"
    );
}

#[test]
fn palette_colors_are_distinct_per_theme() {
    let light = Palette::light();
    let dark = Palette::dark();
    assert_ne!(light.sidebar, dark.sidebar);
    assert_ne!(light.content, dark.content);
    assert_ne!(light.text, dark.text);
}

#[test]
fn block_menu_options_match_block_kinds() {
    let options = block_menu_options();
    assert_eq!(options.len(), BlockKind::all().len() - 1);
    let labels: std::collections::HashSet<&str> = options.iter().map(|(_, l)| *l).collect();
    assert_eq!(labels.len(), options.len());
    assert!(options.iter().all(|(_, l)| !l.is_empty()));
}

#[test]
fn emoji_and_icon_catalogs_search_by_name_and_keywords() {
    assert!(
        EMOJI.len() >= 400,
        "the emoji catalog should be substantial"
    );
    assert!(ICONS.iter().any(|icon| icon.name == "star"));
    assert!(ICONS.iter().any(|icon| icon.name == "lock"));
    assert!(catalog_matches("grinning face", "smile happy", "smil"));
    assert!(catalog_matches("rocket", "space launch", "launch"));
    assert!(catalog_matches("star", "", "STAR"));
    assert!(!catalog_matches("rocket", "space launch", "banana"));
    assert!(catalog_matches("rocket", "space launch", "  "));
}

#[test]
fn image_upload_validation_normalizes_and_rejects_unsafe_svg() {
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28, 233, 0, 0, 0, 4,
        103, 65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 14,
        195, 0, 0, 14, 195, 1, 199, 111, 168, 100, 0, 0, 0, 13, 73, 68, 65, 84, 24, 87, 99, 248,
        207, 192, 240, 31, 0, 5, 0, 1, 255, 166, 92, 155, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
        96, 130,
    ];
    assert!(extension_allowed("photo.PNG"));
    assert!(extension_allowed("icon.svgz"));
    assert!(!extension_allowed("notes.txt"));
    let png = validate_bytes(PNG, 256).expect("valid png");
    assert_eq!((png.width, png.height), (1, 1));
    assert_eq!(png.mime, "image/webp");
    assert!(png.data.starts_with(b"RIFF"));
    assert_eq!(&png.data[8..12], b"WEBP");

    // 1-bit PNG line art stays lossless PNG.
    use base64::Engine as _;
    let one_bit = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAgAAAAEAQAAAACbtkNdAAAAEElEQVR4nGNYxRDKsIohFAAIqgH/HV1+1gAAAABJRU5ErkJggg==")
        .unwrap();
    let kept = validate_bytes(&one_bit, 256).expect("valid 1-bit png");
    assert_eq!(kept.mime, "image/png");
    assert_eq!((kept.width, kept.height), (8, 4));
    assert_eq!(kept.data[24], 1);
    assert!(kept.data.starts_with(b"\x89PNG\r\n\x1a\n"));

    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="red"/></svg>"#;
    let rendered = validate_bytes(svg, 32).expect("valid svg");
    assert_eq!((rendered.width, rendered.height), (32, 32));
    assert_eq!(rendered.mime, "image/svg+xml");
    assert!(rendered.data.starts_with(b"<svg"));
    let sanitized = String::from_utf8(rendered.data).unwrap();
    assert!(!sanitized.contains("<script"));

    let unsafe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    assert!(validate_bytes(unsafe_svg, 32).is_err());
    let event_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onmouseover="alert(1)"><rect width="4" height="4"/></svg>"#;
    assert!(validate_bytes(event_svg, 32).is_err());
    let external_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="file:///etc/passwd"/></svg>"#;
    assert!(validate_bytes(external_svg, 32).is_err());

    let existing = vec!["ion-workspace-getting-started-subpage-20261218.webp".to_string()];
    assert_eq!(
        ion_of_notes::ui::canonical_media_name(
            "Ion Workspace",
            &["Getting Started".to_string(), "Subpage".to_string()],
            "webp",
            "20261218",
            &[],
        ),
        "ion-workspace-getting-started-subpage-20261218.webp"
    );
    assert_eq!(
        ion_of_notes::ui::canonical_media_name(
            "Ion Workspace",
            &["Getting Started".to_string(), "Subpage".to_string()],
            "webp",
            "20261218",
            &existing,
        ),
        "ion-workspace-getting-started-subpage-20261218-2.webp"
    );
}

fn open_sidebar_settings(
    render: &mut impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
) -> egui::FullOutput {
    render(vec![]);
    let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    render(vec![
        egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key: egui::Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    let settings = render(vec![]);
    click_preview(
        render,
        preview_text(&settings, &ion_of_notes::i18n::t("sidebar")),
    )
}

#[test]
fn sidebar_preset_preview_always_shows_icon_title_and_copy_button() {
    let (_, mut render) = desktop_preview(Workspace::seed("Preset copy fixture"), 930.0);
    let sidebar = open_sidebar_settings(&mut render);
    let copy = preview_text(
        &sidebar,
        egui_material_icons::icons::ICON_CONTENT_COPY.codepoint,
    );
    click_preview(&mut render, copy);
    let copied = render(vec![]);
    let copy_after = preview_text(
        &copied,
        egui_material_icons::icons::ICON_CONTENT_COPY.codepoint,
    );
    let optional = preview_text(&copied, "Optional");
    let name = preview_text(&copied, "Copy of Home");
    assert!(
        copy_after.x < 1220.0 && copy_after.x > optional.x,
        "copy {copy_after:?} optional {optional:?} name {name:?}"
    );
    preview_text(&copied, "Copy of Home");
    preview_text(&copied, "Optional");
    assert!(
        text_shape(
            copied.shapes.iter().map(|shape| &shape.shape),
            egui_material_icons::icons::ICON_CONTENT_COPY.codepoint
        )
        .is_some(),
        "the copy button should remain visible while editing"
    );
}

#[test]
fn adding_new_page_shortcut_keeps_sidebar_settings_open() {
    let (_, mut render) = desktop_preview(Workspace::seed("Sidebar shortcut page"), 930.0);
    let sidebar = open_sidebar_settings(&mut render);
    let editor = click_preview(&mut render, preview_text(&sidebar, "New tab"));
    click_preview(&mut render, preview_text(&editor, "Add shortcut"));
    let menu = render(vec![]);
    click_preview(&mut render, preview_text(&menu, "New page"));
    for _ in 0..3 {
        render(vec![]);
    }
    let result = render(vec![]);
    preview_text(&result, "Tab presets");
    preview_text(&result, "Untitled");
}

#[test]
fn sidebar_catalog_row_is_a_full_button_with_overlay_controls() {
    let mut workspace = Workspace::seed("Catalog row fixture");
    let mut preset = ion_of_notes::model::SidebarPreset::new();
    preset.layout.tabs[0].title = "Custom preset".into();
    preset
        .layout
        .add_shortcut("p-custom-shortcut", "Preset shortcut");
    workspace.settings.sidebar_presets.push(preset);
    let (_, mut render) = desktop_preview(workspace, 930.0);
    let sidebar = open_sidebar_settings(&mut render);
    assert!(
        text_shape(
            sidebar.shapes.iter().map(|shape| &shape.shape),
            "Preset shortcut"
        )
        .is_none()
    );
    let title = preview_text(&sidebar, "Custom preset");
    let more = sidebar
        .shapes
        .iter()
        .filter_map(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                egui_material_icons::icons::ICON_MORE_HORIZ.codepoint,
            )
        })
        .map(|text| text.pos + text.galley.rect.center().to_vec2())
        .find(|point| (point.y - title.y).abs() < 8.0 && point.x > title.x)
        .expect("preset row more button");
    let opened = click_preview(&mut render, more);
    let delete_label = preview_text(&opened, "Delete preset");
    let popup_width = opened
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.rect.contains(delete_label) && rect.rect.width() > 40.0 =>
            {
                Some(rect.rect.width())
            }
            _ => None,
        })
        .min_by(f32::total_cmp)
        .expect("preset options popup frame");
    assert!(
        popup_width < 220.0,
        "preset options menu should fit its label, got {popup_width}"
    );
    assert!(
        text_shape(
            opened.shapes.iter().map(|shape| &shape.shape),
            "Preset shortcut"
        )
        .is_none(),
        "the overlay menu must not activate the row behind it"
    );
    render(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    render(vec![]);
    let row_point = egui::pos2(title.x + 120.0, title.y);
    click_preview(&mut render, row_point);
    let selected = render(vec![]);
    preview_text(&selected, "Preset shortcut");
}

#[test]
fn detailed_select_option_description_is_inside_the_clickable_button() {
    let (_, mut render) = desktop_preview(Workspace::seed("Preset dropdown fixture"), 930.0);
    render(vec![]);
    let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    render(vec![
        egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key: egui::Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    let settings = render(vec![]);
    let sidebar = click_preview(
        &mut render,
        preview_text(&settings, &ion_of_notes::i18n::t("sidebar")),
    );
    let editor = click_preview(&mut render, preview_text(&sidebar, "New tab"));
    let optional = preview_text(&editor, "Optional");
    click_preview(&mut render, optional);
    let popup = render(vec![]);
    let detail = preview_text(&popup, "New members start with this preset");
    let selected = click_preview(&mut render, detail);
    let default_option = selected
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Default"))
        .map(|text| text.pos + text.galley.rect.center().to_vec2())
        .find(|point| (point.y - optional.y).abs() < 4.0)
        .unwrap_or_else(|| panic!("classification trigger did not switch to Default"));
    assert!(default_option.x > 400.0);
    let after = render(vec![]);
    assert!(
        text_shape(
            after.shapes.iter().map(|shape| &shape.shape),
            "New members start with this preset"
        )
        .is_none(),
        "the option popup should close after choosing the description row"
    );
}

#[test]
fn shared_checkbox_centers_box_and_label_and_uses_shared_control() {
    use egui::{Context, RawInput};
    use ion_of_notes::ui::Palette;

    let palette = Palette::for_theme(true);
    let ctx = Context::default();
    let mut checked = false;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ion_of_notes::ui::checkbox(ui, &mut checked, "Ativado", &palette);
    });
    output.textures_delta.clear();
    let mut box_center = None;
    let mut text_center = None;
    for shape in &output.shapes {
        match &shape.shape {
            egui::Shape::Rect(rect)
                if (rect.rect.width() - 16.0).abs() < 0.5
                    && (rect.rect.height() - 16.0).abs() < 0.5 =>
            {
                box_center = Some(rect.rect.center().y);
            }
            egui::Shape::Text(text) if text.galley.text() == "Ativado" => {
                text_center = Some(
                    (text.pos.y + text.galley.mesh_bounds.top())
                        .midpoint(text.pos.y + text.galley.mesh_bounds.bottom()),
                );
            }
            _ => {}
        }
    }
    let box_center = box_center.expect("checkbox box");
    let text_center = text_center.expect("checkbox label");
    assert!(
        (box_center - text_center).abs() < 0.75,
        "checkbox {box_center} and label {text_center} centers differ"
    );

    let click = egui::pos2(30.0, 10.0);
    for events in [
        vec![egui::Event::PointerMoved(click)],
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    ] {
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ion_of_notes::ui::checkbox(ui, &mut checked, "Ativado", &palette);
            },
        );
        output.textures_delta.clear();
    }
    assert!(checked, "clicking the label should toggle the checkbox");

    let source = include_str!("../src/ui/dialogs/settings_pages/dictionaries.rs");
    assert!(!source.contains(".checkbox("), "raw ui.checkbox remains");
    assert!(source.contains("checkbox("), "shared checkbox missing");
    for page in [
        include_str!("../src/ui/dialogs/settings_pages/people.rs"),
        include_str!("../src/ui/dialogs/settings_pages/server.rs"),
        include_str!("../src/ui/dialogs/onboarding.rs"),
    ] {
        assert!(!page.contains(".checkbox("), "raw ui.checkbox remains");
        assert!(page.contains("checkbox("), "shared checkbox missing");
    }
}

#[test]
fn image_limits_use_five_megabytes_not_pixel_dimensions() {
    use image::ImageEncoder as _;
    let source = include_str!("../src/media.rs");
    assert!(source.contains("MAX_BYTES: usize = 5 * 1024 * 1024"));
    assert!(!source.contains("max {MAX_DIMENSION}px per side"));

    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &vec![200_u8; 3000 * 4 * 4],
            3000,
            4,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    assert!(png.len() < 5 * 1024 * 1024);
    let normalized =
        validate_bytes(&png, 256).expect("a wide image within the byte limit is accepted");
    assert_eq!(normalized.width, 256);
    assert!(normalized.height >= 1);
    assert_eq!(normalized.mime, "image/webp");

    let oversized = vec![0_u8; 5 * 1024 * 1024 + 1];
    let error = validate_bytes(&oversized, 256).unwrap_err();
    assert!(error.contains("5 MB"), "unexpected size error: {error}");
}

#[test]
fn emoji_entries_have_known_categories() {
    for entry in EMOJI.iter().take(50) {
        assert!(EmojiCategory::all().contains(&category_for(entry)));
    }
}

#[test]
fn icon_catalog_uses_the_material_icon_font() {
    assert!(
        ICONS.len() >= 60,
        "the Material icon picker should be substantial, got {}",
        ICONS.len()
    );
    let mut names = HashSet::new();
    for entry in ICONS {
        assert!(!entry.name.is_empty());
        assert_eq!(entry.name, entry.name.to_lowercase(), "icon name");
        assert!(
            names.insert(entry.name),
            "duplicate icon name: {}",
            entry.name
        );
        assert!(
            !entry.icon.codepoint.is_empty(),
            "{} has no Material codepoint",
            entry.name
        );
        let family = format!("{:?}", entry.icon.font_family());
        assert!(
            family.contains("material-icons"),
            "{} is not using the Material icon font",
            entry.name
        );
    }
}

#[test]
fn custom_icon_artwork_was_replaced_by_the_material_package() {
    let icons = include_str!("../src/ui/icons.rs");
    let catalog = include_str!("../src/ui/icon_catalog.rs");
    let switcher = include_str!("../src/ui/switcher.rs");
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    let palette = include_str!("../src/ui/palette.rs");
    let picker = include_str!("../src/ui/page_icon.rs");
    assert!(icons.contains("egui_material_icons"));
    assert!(!icons.contains("fn draw_book"));
    assert!(!icons.contains("painter.line("));
    assert!(!icons.contains("painter.circle_stroke("));
    assert!(!catalog.contains("draw: draw_"));
    assert!(!switcher.contains("fn draw_chat"));
    assert!(!toolbar.contains("fn draw_check"));
    assert!(palette.contains("egui_material_icons::initialize"));
    assert!(picker.contains("format!(\"icon:{}\""));
    assert!(!picker.contains("shape:"));
    assert!(!icons.contains("shape:"));
    assert!(icons.contains("strip_prefix(\"icon:\")"));
}

#[test]
fn glyphs_are_centered_by_their_ink_not_the_font_box() {
    let context = egui::Context::default();
    let mut ink_center = egui::Pos2::ZERO;
    let mut cell_center = egui::Pos2::ZERO;
    let mut has_ink = false;
    let mut output = context.run_pass(egui::RawInput::default(), |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("glyph-test"),
        ));
        let galley = painter.layout_no_wrap(
            "H".to_string(),
            egui::FontId::proportional(20.0),
            egui::Color32::WHITE,
        );
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(40.0));
        let pos = rect.center() - galley.mesh_bounds.center().to_vec2();
        ink_center = pos + galley.mesh_bounds.center().to_vec2();
        cell_center = rect.center();
        has_ink = galley.mesh_bounds.width() > 0.0 && galley.mesh_bounds.height() > 0.0;
    });
    output.textures_delta.clear();
    assert!(has_ink);
    assert!(ink_center.distance(cell_center) < 0.01);
}

#[test]
fn catalog_metadata_is_lowercase_for_normalized_search() {
    for entry in EMOJI {
        assert_eq!(entry.name, entry.name.to_lowercase(), "emoji name");
        assert_eq!(
            entry.keywords,
            entry.keywords.to_lowercase(),
            "emoji keywords"
        );
    }
    for entry in ICONS {
        assert_eq!(entry.name, entry.name.to_lowercase(), "icon name");
        assert_eq!(
            entry.keywords,
            entry.keywords.to_lowercase(),
            "icon keywords"
        );
    }
}

#[test]
fn idle_and_popup_frames_skip_the_undo_snapshot() {
    assert!(!frame_may_mutate(true, false, false, false));
    assert!(!frame_may_mutate(true, false, true, true));
    assert!(frame_may_mutate(true, false, true, false));
    assert!(frame_may_mutate(true, true, false, true));
    assert!(frame_may_mutate(false, false, false, true));
}

#[test]
fn cursor_index_groups_by_page_and_block() {
    let cursor = |page: &str, block: &str| Awareness {
        session_id: "s".to_string(),
        member_id: "m".to_string(),
        name: "n".to_string(),
        color: "#000000".to_string(),
        page_id: page.to_string(),
        block_id: block.to_string(),
        index: 0,
        selection_end: None,
    };
    let cursors = vec![
        cursor("page-a", "block-1"),
        cursor("page-a", "block-1"),
        cursor("page-a", "block-2"),
        cursor("page-b", "block-1"),
    ];
    let index = index_cursors(&cursors, "page-a");
    assert_eq!(index.get("block-1").map(Vec::len), Some(2));
    assert_eq!(index.get("block-2").map(Vec::len), Some(1));
    assert!(!index.contains_key("page-b"));
}

#[test]
fn number_formats_group_thousands_and_decimals() {
    assert_eq!(format_number(0.0, NumberFormat::CommaThousands), "0");
    assert_eq!(format_number(1234.0, NumberFormat::CommaThousands), "1,234");
    assert_eq!(
        format_number(1234.5, NumberFormat::CommaThousands),
        "1,234.5"
    );
    assert_eq!(format_number(1234.5, NumberFormat::DotThousands), "1.234,5");
    assert_eq!(
        format_number(-1234.5, NumberFormat::CommaThousands),
        "-1,234.5"
    );
}

#[test]
fn time_formats_convert_between_24_and_12_hour_clocks() {
    assert_eq!(
        format_timestamp("Nov 09, 2026 15:05", TimeFormat::Hour24),
        "Nov 09, 2026 15:05"
    );
    assert_eq!(
        format_timestamp("Nov 09, 2026 15:05", TimeFormat::Hour12),
        "Nov 09, 2026 3:05 PM"
    );
    assert_eq!(
        format_timestamp("not a date", TimeFormat::Hour12),
        "not a date"
    );
}

#[test]
fn iso_timestamps_are_shown_in_local_time() {
    let iso = "2026-12-01T13:29:52.328732300+00:00";
    let expected = iso
        .parse::<jiff::Timestamp>()
        .unwrap()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%b %d, %Y %H:%M")
        .to_string();
    assert_eq!(format_timestamp(iso, TimeFormat::Hour24), expected);
}

#[test]
fn app_bar_follows_the_sidebar_but_keeps_a_compact_width() {
    assert_eq!(app_bar_left_width(266.0, 1.0), 266.0);
    assert_eq!(app_bar_left_width(266.0, 0.0), 92.0);
    assert_eq!(app_bar_left_width(266.0, 0.5), 133.0);
}

#[test]
fn page_icons_fall_back_to_the_uppercase_title_letter() {
    assert_eq!(page_icon_letter("", "home"), "H");
    assert_eq!(page_icon_letter("  ", "  getting started"), "G");
    assert_eq!(page_icon_letter("★", "home"), "★");
    assert_eq!(page_icon_letter("", ""), "?");
    assert_eq!(page_icon_letter("", "éclair"), "É");
}

#[test]
fn search_filters_match_title_creator_scope_and_comments() {
    let mut ws = Workspace::new("w");
    let mut parent = Page::new("parent", "Home", "");
    parent.created_by = "Owner".to_string();
    let mut child = Page::new("child", "Child page", "");
    child.parent = Some("parent".to_string());
    child.created_by = "Guest".to_string();
    child.comments.push(ion_of_notes::model::Comment::new(
        "c",
        "Guest",
        "hello",
        "Nov 12, 2026 10:00",
    ));
    ws.add_page(parent).unwrap();
    ws.add_page(child).unwrap();

    let child_page = ws.page("child").unwrap();
    assert!(search_page_matches(
        &ws,
        child_page,
        "child",
        true,
        Some("Guest"),
        Some("parent"),
        true
    ));
    assert!(!search_page_matches(
        &ws, child_page, "home", true, None, None, false
    ));
    assert!(!search_page_matches(
        &ws,
        child_page,
        "",
        false,
        Some("Owner"),
        None,
        false
    ));
    assert!(search_page_matches(
        &ws,
        child_page,
        "",
        false,
        None,
        Some("parent"),
        false
    ));
}

#[test]
fn block_drop_and_split_indices_cover_the_edges() {
    assert_eq!(drop_index(0, None, false), 0);
    assert_eq!(drop_index(3, Some(0), true), 0);
    assert_eq!(drop_index(3, Some(0), false), 1);
    assert_eq!(drop_index(3, Some(2), false), 3);
    assert_eq!(drop_index(3, None, false), 3);
    assert_eq!(drop_index(3, Some(99), true), 3);
    assert_eq!(split_index(3, 0), Some(1));
    assert_eq!(split_index(3, 2), Some(3));
    assert_eq!(split_index(0, 0), None);
}

#[test]
fn backspace_on_an_empty_block_targets_a_neighbour() {
    // Deleting a middle or last block focuses the previous block at its end.
    assert_eq!(backspace_target(3, 2), Some((1, true)));
    assert_eq!(backspace_target(3, 1), Some((0, true)));
    // Deleting the first block focuses the following block at its start.
    assert_eq!(backspace_target(3, 0), Some((1, false)));
    // A page with one block keeps that block; unknown ids are ignored.
    assert_eq!(backspace_target(1, 0), None);
    assert_eq!(backspace_target(3, 99), None);
}

#[test]
fn emoji_grid_offers_gender_and_skin_tone_variants() {
    let variants = emoji_variants();
    assert!(
        variants.len() >= 250,
        "expected the generated variant set, got {}",
        variants.len()
    );
    let find = |glyph: &str| {
        variants
            .iter()
            .find(|(candidate, _)| candidate == glyph)
            .map(|(_, name)| name.clone())
    };
    assert!(find("👨🏻").is_some_and(|name| name.contains("man light skin tone")));
    assert!(find("👩🏿").is_some_and(|name| name.contains("woman dark skin tone")));
    assert!(find("🏃‍♀️").is_some_and(|name| name.contains("woman running")));
    assert!(find("🧜‍♂️").is_some_and(|name| name.contains("merman")));
    assert!(
        variants
            .iter()
            .all(|(glyph, name)| !glyph.is_empty() && !name.is_empty())
    );
}

#[test]
fn picker_filter_field_fills_and_centers_its_container() {
    let picker = include_str!("../src/ui/emoji_picker.rs");
    assert!(picker.contains("widgets::input_field"));
    let widgets = include_str!("../src/ui/widgets/forms.rs");
    let start = widgets.find("fn input_field").unwrap();
    let field = &widgets[start..];
    assert!(
        field.contains(".min_size(text_rect.size())")
            && field.contains("rect.min + Vec2::new(SPACE_8, 0.0)"),
        "the filter must fill the fixed-height container"
    );
    assert!(
        field.contains(".align(Align2::LEFT_CENTER)"),
        "the filter hint/text must be vertically centered"
    );
    let page_icon = include_str!("../src/ui/page_icon.rs");
    assert!(page_icon.contains("emoji_picker::picker_content"));
}

#[test]
fn inline_styles_are_not_applied_to_whole_blocks() {
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    assert!(
        !toolbar.contains("ToggleSelectedBlocksFormat"),
        "the toolbar must not bold/italic whole blocks"
    );
    let text_target = toolbar
        .find("if let Target::Text(block, text) = &target")
        .expect("inline format controls belong to a text selection");
    let format_loop = toolbar
        .find("for (format, is_active) in formats.iter().zip(&active)")
        .expect("inline format loop");
    assert!(
        format_loop > text_target,
        "inline format controls must render inside the text-selection branch"
    );
}

#[test]
fn block_viewport_culling_keeps_the_overscan_band() {
    let viewport = (100.0, 500.0);
    assert!(block_outside_viewport(-200.0, 40.0, viewport, 100.0));
    assert!(!block_outside_viewport(90.0, 40.0, viewport, 100.0));
    assert!(!block_outside_viewport(480.0, 40.0, viewport, 100.0));
    assert!(block_outside_viewport(650.0, 40.0, viewport, 100.0));
}

#[test]
fn uncached_block_estimates_grow_with_kind_and_text() {
    assert!(
        estimate_block_height(BlockKind::Heading1, 0)
            > estimate_block_height(BlockKind::Paragraph, 0)
    );
    assert!(
        estimate_block_height(BlockKind::Paragraph, 400)
            > estimate_block_height(BlockKind::Paragraph, 0)
    );
    assert!(
        estimate_block_height(BlockKind::Table, 0) > estimate_block_height(BlockKind::TableRow, 0)
    );
}

#[test]
fn status_chip_color_is_stable_for_known_statuses() {
    assert_eq!(status_color("Done"), status_color("Done"));
    assert_ne!(status_color("Done"), status_color("In progress"));
    assert_ne!(status_color("Unknown"), status_color("Not started"));
}

#[test]
fn settings_search_matches_titles_and_descriptions_case_insensitively() {
    assert!(settings_matches("", "Anything", "Anything"));
    assert!(settings_matches("  ", "Anything", "Anything"));
    assert!(settings_matches("LANG", "Language", "Choose a language"));
    assert!(settings_matches(
        "appearance",
        "Preferences",
        "Appearance and input"
    ));
    assert!(!settings_matches(
        "billing",
        "People",
        "Manage who can access"
    ));
}

#[test]
fn settings_rows_filter_inside_the_open_section() {
    let all = rows_for("Preferences");
    assert!(!all.is_empty());
    assert_eq!(visible_rows("Preferences", "").len(), all.len());
    assert_eq!(visible_rows("Preferences", "   ").len(), all.len());

    let language = visible_rows("Preferences", "language");
    assert_eq!(
        language.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec!["language", "spellchecker"]
    );

    let export = visible_rows("General", "export");
    assert!(export.iter().any(|row| row.id == "data_export"));
    assert!(export.iter().all(|row| row.section == "Export"));

    assert!(visible_rows("Preferences", "no-such-setting").is_empty());
    assert!(visible_rows("People", "zzz").is_empty());

    // A row match keeps its section visible even when the section description
    // does not contain the query.
    assert!(section_matches(
        "high contrast",
        "Preferences",
        "Appearance, input options, language and time"
    ));
    assert!(!section_matches(
        "no-such-setting",
        "Preferences",
        "Appearance, input options, language and time"
    ));
}

#[test]
fn every_settings_row_is_unique_and_searchable() {
    for page in [
        "Preferences",
        "General",
        "Offline",
        "People",
        "AI assistant",
    ] {
        let rows = rows_for(page);
        assert!(!rows.is_empty(), "{page} should have rows");
        let mut ids = HashSet::new();
        for row in rows {
            assert!(ids.insert(row.id), "{page} has duplicate id {}", row.id);
            assert!(!row.title.trim().is_empty());
            assert!(!row.description.trim().is_empty());
            assert!(!row.section.trim().is_empty());
            assert!(
                visible_rows(page, row.title)
                    .iter()
                    .any(|found| found.id == row.id),
                "{page}:{} does not match its own title",
                row.id
            );
        }
    }
}

#[test]
fn commit_plan_uses_patch_for_changed_pages_and_replace_for_structure() {
    assert_eq!(plan_for(&PageDiff::default()), CommitPlan::None);

    let changed = PageDiff {
        changed: vec!["a".to_string()],
        ..PageDiff::default()
    };
    assert_eq!(
        plan_for(&changed),
        CommitPlan::Update(vec!["a".to_string()])
    );

    let added = PageDiff {
        added: vec!["b".to_string()],
        ..PageDiff::default()
    };
    assert_eq!(plan_for(&added), CommitPlan::Replace);

    let reordered = PageDiff {
        reordered: true,
        ..PageDiff::default()
    };
    assert_eq!(plan_for(&reordered), CommitPlan::Replace);
}

#[test]
fn a_comment_spanning_blocks_counts_once_on_each_block() {
    let mut ws = Workspace::seed("spanning");
    ws.comments.push(CommentDto {
        object: "comment".to_string(),
        id: "span-1".to_string(),
        parent: ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        discussion_id: "discussion-span".to_string(),
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "h1".to_string(),
            start: 0,
            end: 4,
            ranges: vec![
                CommentRange {
                    block_id: "h1".to_string(),
                    start: 0,
                    end: 4,
                },
                CommentRange {
                    block_id: "h2".to_string(),
                    start: 0,
                    end: 4,
                },
            ],
        }),
        created_time: "Nov 30, 2026 10:00".to_string(),
        last_edited_time: "Nov 30, 2026 10:00".to_string(),
        created_by: UserRef::new("m-owner"),
        rich_text: vec![RichText::text("Cross-block")],
        attachments: Vec::new(),
        display_name: None,
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: Vec::new(),
    });
    let counts = comment_counts(&ws, "p-home");
    assert_eq!(counts.get("h1"), Some(&1));
    assert_eq!(counts.get("h2"), Some(&1));
    let ranges = comment_ranges_by_block(&ws, "p-home");
    assert_eq!(ranges.get("h1"), Some(&vec![(0, 4)]));
    assert_eq!(ranges.get("h2"), Some(&vec![(0, 4)]));
    let threads = inline_threads(&ws, "p-home");
    assert_eq!(threads.len(), 1, "one comment must stay one thread");
    assert_eq!(threads[0].block_ids, vec!["h1", "h2"]);
    assert_eq!(threads[0].excerpt, "A sh\nOver");
    assert_eq!(threads[0].comments.len(), 1);
    let marks = comment_marks_by_block(&ws, "p-home");
    assert_eq!(marks.get("h1").unwrap()[0].comment_id, "span-1");
    assert_eq!(marks.get("h2").unwrap()[0].comment_id, "span-1");
}

#[test]
fn replies_are_ordered_under_their_parent_comment() {
    let mut ws = Workspace::seed("replies");
    let page = ws.page_mut("p-home").unwrap();
    page.comments
        .push(Comment::new("c1", "Ana", "First", "Nov 30, 2026 10:00"));
    page.comments.push(Comment::reply(
        "c1",
        "r1",
        "Bia",
        "Reply one",
        "Nov 30, 2026 10:05",
    ));
    page.comments
        .push(Comment::new("c2", "Caio", "Second", "Nov 30, 2026 10:02"));
    page.comments.push(Comment::reply(
        "c2",
        "r2",
        "Duda",
        "Reply two",
        "Nov 30, 2026 10:06",
    ));
    let views = page_comment_views(page);
    let ordered = ordered_comments(&views);
    let ids: Vec<&str> = ordered.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, vec!["c1", "r1", "c2", "r2"]);
    assert_eq!(
        views
            .iter()
            .find(|view| view.id == "r1")
            .and_then(|view| view.reply_to.as_deref()),
        Some("c1")
    );
}

#[test]
fn toolbar_buttons_keep_the_selection_and_report_their_rect() {
    let page = include_str!("../src/ui/render/content/page.rs");
    assert!(page.contains("let toolbar_rect = if let Some(anchor) = anchor"));
    assert!(page.contains("!inside_toolbar && text_selection.is_none()"));
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    assert!(toolbar.contains(") -> Option<Rect>"));
}

#[test]
fn the_comment_panel_republishes_its_target_before_sending() {
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    let panel = toolbar
        .split("fn render_comment_panel")
        .nth(1)
        .and_then(|rest| rest.split("fn render_react_panel").next())
        .expect("comment panel function");
    let select = panel
        .find("Command::SetInlineSelection")
        .expect("send must re-publish the selection");
    let add = panel
        .find("Command::AddInlineComment")
        .expect("send must add the comment");
    assert!(select < add, "the target must be set before the send");
    assert!(
        !panel.contains("Command::CloseBlockToolbarPanel"),
        "a failed send must keep the panel open so its status is visible"
    );
}

#[test]
fn inline_comments_survive_a_crdt_sync() {
    let server = WorkspaceServer::new(Workspace::seed("crdt-comments"));
    let mut client = Client::with_token(server, "owner-token");
    let _ = client.crdt_sync("p-home", None).unwrap();
    let input = CommentInput {
        parent: ParentDto::Block {
            block_id: "h1".to_string(),
        },
        discussion_id: None,
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "h1".to_string(),
            start: 0,
            end: 4,
            ranges: vec![CommentRange {
                block_id: "h1".to_string(),
                start: 0,
                end: 4,
            }],
        }),
        rich_text: vec![RichText::text("Anchored through CRDT")],
        attachments: Vec::new(),
        display_name: Some(CommentDisplayName::Custom {
            name: "Local user".to_string(),
        }),
    };
    let comment = client.create_comment_v2(&input).unwrap();
    assert_eq!(comment.anchor.as_ref().unwrap().all_ranges().len(), 1);
    let ws = client.workspace().unwrap();
    assert_eq!(comment_counts(&ws, "p-home").get("h1"), Some(&1));
    assert!(comment_ranges_by_block(&ws, "p-home").contains_key("h1"));
}

#[test]
fn comments_are_listed_per_block_with_a_send_icon() {
    let page = include_str!("../src/ui/render/content/page_comments.rs");
    assert!(page.contains("send_button(ui, SPACE_32"));
    assert!(!page.contains("i18n::t(\"inline_comments\")"));
    assert!(page.contains("threads_for_block"));
    assert!(page.contains("render_thread_quote"));
    let blocks = include_str!("../src/ui/render/content/blocks.rs");
    assert!(blocks.contains("Command::HoverComment"));
    assert!(blocks.contains("Command::OpenBlockCommentsAt"));
    assert!(page.contains("picker_content("));
    assert!(page.contains("EmojiCategory::People"));
    assert!(page.contains(".frame(egui::Frame::NONE)"));
    assert!(page.contains("egui::Popup::menu(&mention)"));
    assert!(page.contains("render_mention_menu"));
    assert!(page.contains("draw_attachment"));
    assert!(page.contains("draw_mention"));
    assert!(page.contains("egui::Popup::menu(&more)"));
    assert!(page.contains("egui::Popup::menu(&react)"));
    assert!(page.contains("reaction_chip("));
    let page_icon = include_str!("../src/ui/page_icon.rs");
    assert!(page_icon.contains("emoji_picker::picker_content"));
    let picker = include_str!("../src/ui/emoji_picker.rs");
    assert!(picker.contains("pub(super) fn filter_field"));
    assert!(picker.contains("pub(super) fn category_bar"));
    assert!(picker.contains("pub(super) fn picker_content"));
    assert!(blocks.contains("row_rect.right() + SPACE_12 + SPACE_20"));
    assert!(blocks.contains("Command::OpenBlockCommentsAt"));
    let app = include_str!("../src/ui/app.rs");
    assert!(app.contains("discussion_peek"));
    assert!(app.contains("SPACE_24 as i8"));
    let toolbar = include_str!("../src/ui/render/content/toolbar.rs");
    assert!(toolbar.contains("send_button(ui, SELECTION_BUTTON_SIZE"));
    assert!(!toolbar.contains("RichText::new(\"Send\")"));
}

#[test]
fn each_user_keeps_at_most_one_reaction_per_comment() {
    let mut reactions = Vec::new();
    toggle_user_reaction(&mut reactions, "👍", "Local user");
    toggle_user_reaction(&mut reactions, "❤️", "Local user");
    assert_eq!(reactions.len(), 1);
    assert_eq!(reactions[0].emoji, "❤️");
    toggle_user_reaction(&mut reactions, "❤️", "Local user");
    assert!(reactions.is_empty());
}

#[test]
fn hiding_the_sidebar_skips_its_panel_instead_of_using_a_zero_width() {
    let app = include_str!("../src/ui/app.rs");
    assert!(app.contains("if sidebar_width >= 1.0 {"));
    assert!(app.contains(".exact_size(sidebar_width)"));
    assert!(app.contains("pane_ui.set_clip_rect("));
}

#[test]
fn page_header_offers_icon_cover_and_comment_actions() {
    let page = include_str!("../src/ui/render/content/page.rs");
    for action in ["add_icon", "add_cover", "add_comment_action", "add_default"] {
        assert!(page.contains(action), "page header is missing {action}");
    }
}

#[test]
fn sidebar_uses_blank_or_filled_document_icons() {
    let sidebar = include_str!("../src/ui/render/sidebar/page_tree.rs");
    assert!(sidebar.contains("paint_page_icon"));
    let navigation = include_str!("../src/ui/widgets/navigation.rs");
    assert!(navigation.contains("page.has_content()"));
    let icons = include_str!("../src/ui/icons.rs");
    assert!(icons.contains("ICON_DESCRIPTION"));
    assert!(icons.contains("draw_material_icon_filled"));
}

#[test]
fn comments_expose_the_full_action_menu() {
    let page = include_str!("../src/ui/render/content/page_comments.rs");
    for action in [
        "ToggleCommentResolved",
        "ToggleCommentRead",
        "BeginEditComment",
        "CopyCommentLink",
        "ToggleCommentMuted",
        "ToggleCommentReaction",
        "DeletePageComment",
        "DeleteInlineComment",
        "OpenDiscussion",
    ] {
        assert!(page.contains(action), "comment menu is missing {action}");
    }
}

#[test]
fn library_context_menu_exposes_the_notion_actions_and_last_editor() {
    let library = include_str!("../src/ui/render/library.rs");
    for action in [
        "add_to_favorites",
        "remove_from_favorites",
        "edit_icon",
        "open_in_new_tab",
        "open_in_side_peek",
        "copy_link",
        "move_to",
        "move_to_trash",
        "last_edited",
        "BeginRenamePage",
    ] {
        assert!(
            library.contains(action),
            "Library context menu is missing {action}"
        );
    }
}

#[test]
fn peek_modes_default_to_side_and_expose_every_label() {
    assert_eq!(PeekMode::default(), PeekMode::Side);
    assert_eq!(PeekMode::Side.label(), "Side peek");
    assert_eq!(PeekMode::Center.label(), "Center peek");
    assert_eq!(PeekMode::FullPage.label(), "Full page");
    assert_eq!(PeekMode::NewTab.label(), "New tab");
}

#[test]
fn library_trash_shows_only_trashed_pages() {
    let mut live = Page::new("live", "Live", "");
    live.archived = false;
    let mut trashed = Page::new("trash", "Trashed", "");
    trashed.trashed = true;
    let mut archived = Page::new("archive", "Archived", "");
    archived.archived = true;
    let pages = vec![live, trashed, archived];
    let shared = HashSet::new();
    let trash = pages_for_view(&pages, "Trash", &shared);
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].id, "trash");
    let recents = pages_for_view(&pages, "Recents", &shared);
    assert_eq!(recents.len(), 1);
    assert_eq!(recents[0].id, "live");
}

#[test]
fn library_views_filter_pages() {
    let mut favorite = Page::new("fav", "Favorite", "F");
    favorite.favorite = true;
    let shared_page = Page::new("shared", "Shared", "S");
    let private = Page::new("private", "Private", "P");
    let mut archived = Page::new("archived", "Archived", "A");
    archived.archived = true;
    let pages = vec![favorite, shared_page, private, archived];
    let shared = HashSet::from(["shared".to_string()]);

    let favorites = pages_for_view(&pages, "Favorites", &shared);
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].id, "fav");

    let shared_pages = pages_for_view(&pages, "Shared", &shared);
    assert_eq!(shared_pages.len(), 1);
    assert_eq!(shared_pages[0].id, "shared");

    assert_eq!(pages_for_view(&pages, "Private", &shared).len(), 2);
    assert_eq!(pages_for_view(&pages, "Recents", &shared).len(), 3);
    assert_eq!(pages_for_view(&pages, "Archive", &shared).len(), 1);
    assert_eq!(pages_for_view(&pages, "Archive", &shared)[0].id, "archived");
    assert!(pages_for_view(&pages, "Agents", &shared).is_empty());
}

#[test]
fn invite_helpers_parse_validate_and_name_emails() {
    assert_eq!(
        parse_invite_emails("a@b.com, c@d.org, , "),
        vec!["a@b.com", "c@d.org"]
    );
    assert!(is_valid_email("a@b.com"));
    assert!(!is_valid_email("nope"));
    assert!(!is_valid_email("a@b"));
    assert_eq!(member_name_from_email("jane.doe@example.com"), "Jane Doe");
}

#[test]
fn pending_edits_debounces_and_forces_flush() {
    let mut pending = PendingEdits::new(0.25);
    assert!(!pending.should_flush(0.0));

    pending.mark(1.0);
    assert!(!pending.should_flush(1.1));
    assert!(pending.should_flush(1.25));

    pending.force();
    assert!(pending.should_flush(1.26));
    pending.flushed();
    assert!(!pending.should_flush(2.0));
}

#[test]
fn pending_edits_waiting_clears_force_but_keeps_the_change() {
    let mut pending = PendingEdits::new(0.25);
    pending.mark(1.0);
    pending.force();
    pending.waiting();
    assert!(pending.is_pending());
    assert!(!pending.should_flush(1.1));
    assert!(pending.should_flush(1.25));
}

#[derive(Clone, Default)]
struct RecordingApi {
    requests: Arc<Mutex<Vec<ApiRequest>>>,
    reject_path: Option<String>,
}

impl RequestTransport for RecordingApi {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        self.requests.lock().unwrap().push(request.clone());
        if self.reject_path.as_deref() == Some(request.path.as_str()) {
            return ApiResponse {
                status: 400,
                body: r#"{"error":"write rejected"}"#.into(),
                request_id: None,
            };
        }
        let body = match request.method {
            Method::Patch => {
                let page: Page = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
                serde_json::to_string(&Envelope::ok(page)).unwrap()
            }
            Method::Put => {
                let workspace: Workspace =
                    serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
                serde_json::to_string(&Envelope::ok(workspace)).unwrap()
            }
            _ => serde_json::to_string(&Envelope::ok(())).unwrap(),
        };
        ApiResponse {
            status: 200,
            body,
            request_id: None,
        }
    }
}

impl CollabTransport for RecordingApi {
    fn crdt_sync(
        &mut self,
        _page_id: &str,
        _state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        Err("not available".to_string())
    }

    fn apply_crdt_update(
        &mut self,
        _page_id: &str,
        _update: &[u8],
        _actor: &str,
    ) -> Result<Vec<u8>, String> {
        Err("not available".to_string())
    }

    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<ion_of_notes::server::realtime::ServerMessage>>
    {
        None
    }

    fn publish_awareness(
        &mut self,
        _awareness: ion_of_notes::server::realtime::Awareness,
    ) -> Result<(), String> {
        Err("not available".to_string())
    }
}

#[test]
fn execute_plan_uses_patch_for_one_page_and_put_for_replace() {
    let workspace = Workspace::seed("x");
    let page = workspace.pages[0].clone();

    let api = RecordingApi::default();
    let mut client = Client::new(api.clone());
    assert!(execute_plan(
        &mut client,
        &workspace,
        &CommitPlan::Update(vec![page.id.clone()])
    ));
    let requests = api.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, Method::Patch);
    assert_eq!(requests[0].path, format!("/api/v2/pages/{}", page.id));
    assert!(
        requests[0].header("ion-of-notes-version").is_some(),
        "editor writes must use the versioned v2 contract"
    );

    let api = RecordingApi::default();
    let mut client = Client::new(api.clone());
    assert!(execute_plan(&mut client, &workspace, &CommitPlan::Replace));
    let requests = api.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, Method::Put);
    assert_eq!(requests[0].path, "/api/v2/workspace");
    assert!(requests[0].header("ion-of-notes-version").is_some());
}

#[test]
fn preset_editor_places_name_and_classification_in_one_button_group() {
    let constants = include_str!("../src/ui/constants.rs");
    assert!(constants.contains("PRESET_CLASSIFICATION_WIDTH"));
    let workspace = include_str!("../src/ui/dialogs/settings_pages/workspace.rs");
    assert!(workspace.contains("PRESET_CLASSIFICATION_WIDTH"));
    assert!(workspace.contains("button_group_row"));
}

#[test]
fn section_picker_hides_sections_already_in_the_active_tab() {
    let menus = include_str!("../src/ui/dialogs/menus.rs");
    assert!(menus.contains("!layout.has_section(label, *source)"));
    let mut layout = ion_of_notes::model::SidebarLayout::default();
    layout.initialize_shortcuts();
    assert!(layout.has_section(
        "Favorites",
        ion_of_notes::model::SidebarSectionSource::Favorites
    ));
    assert!(layout.has_section(
        "Private",
        ion_of_notes::model::SidebarSectionSource::Private
    ));
    assert!(!layout.has_section("Recents", ion_of_notes::model::SidebarSectionSource::Custom));
    layout.add_section("Recents", ion_of_notes::model::SidebarSectionSource::Custom);
    assert!(layout.has_section("Recents", ion_of_notes::model::SidebarSectionSource::Custom));
    let before = layout.sections.len();
    layout.add_section("Recents", ion_of_notes::model::SidebarSectionSource::Custom);
    assert_eq!(layout.sections.len(), before);
}

#[test]
fn dropdown_sections_use_the_shared_menu_style() {
    let widgets = include_str!("../src/ui/widgets.rs");
    assert!(widgets.contains("fn select_section"));
    assert!(widgets.contains("has_following_section"));
    let people = include_str!("../src/ui/dialogs/settings_pages/people.rs");
    assert!(people.contains("select_section("));
    assert!(people.contains("select_popup("));
    assert!(people.contains("Select role"));
}

#[test]
fn button_groups_share_gap_and_height_and_presets_only_save_when_dirty() {
    let constants = include_str!("../src/ui/constants.rs");
    assert!(constants.contains("BUTTON_GROUP_GAP"));
    assert!(constants.contains("BUTTON_GROUP_HEIGHT"));
    let controls = include_str!("../src/ui/widgets/controls.rs");
    assert!(controls.contains("fn button_group_row"));
    assert!(controls.contains("fn button_group_column"));
    let gallery = include_str!("../src/ui/dialogs/component_gallery.rs");
    assert!(gallery.contains("button_group_row"));
    assert!(gallery.contains("button_group_column"));
    let workspace = include_str!("../src/ui/dialogs/settings_pages/workspace.rs");
    assert!(workspace.contains("button_group_row"));
    assert!(workspace.contains(".is_dirty(saved)"));

    let baseline = ion_of_notes::model::SidebarPreset::new();
    assert!(!baseline.is_dirty(None));
    let mut edited = baseline.clone();
    edited.layout.tabs[0].title = "Edited".into();
    assert!(edited.is_dirty(None));
    assert!(!edited.is_dirty(Some(&edited.clone())));
}

#[test]
fn sidebar_preview_columns_keep_a_named_gap() {
    let constants = include_str!("../src/ui/constants.rs");
    assert!(constants.contains("SETTINGS_SIDEBAR_PREVIEW_GAP"));
    let workspace = include_str!("../src/ui/dialogs/settings_pages/workspace.rs");
    assert!(workspace.contains("SETTINGS_SIDEBAR_PREVIEW_GAP"));
}

#[test]
fn action_buttons_share_partial_radius_and_tabs_keep_pill_ends() {
    let controls = include_str!("../src/ui/widgets/controls.rs");
    assert!(!controls.contains("PrimaryPill"));
    assert!(controls.contains("ButtonStyle::Primary"));
    assert!(controls.contains("ButtonStyle::Tab(_) | ButtonStyle::AnimatedTab { .. }"));
    assert!(!controls.contains("AnimatedTab { .. } | ButtonStyle::Primary"));
    let widgets = include_str!("../src/ui/widgets.rs");
    assert!(widgets.contains("ACTION_BUTTON_RADIUS"));
    assert!(!widgets.contains("RADIUS_PILL"));
    for page in [
        include_str!("../src/ui/dialogs/settings_pages/people.rs"),
        include_str!("../src/ui/dialogs/settings_pages/workspace.rs"),
        include_str!("../src/ui/dialogs/settings_pages/dictionaries.rs"),
    ] {
        assert!(!page.contains("PrimaryPill"));
    }
}

#[test]
fn pending_edits_bounds_continuous_typing_with_a_max_hold() {
    let mut pending = PendingEdits::new(1.0);
    pending.observe(
        &PageDiff {
            changed: vec!["a".to_string()],
            ..PageDiff::default()
        },
        0.0,
    );
    for step in 1..10 {
        pending.observe(
            &PageDiff {
                changed: vec![format!("a{step}")],
                ..PageDiff::default()
            },
            step as f64 * 0.5,
        );
        assert!(!pending.should_flush(step as f64 * 0.5 + 0.4));
    }
    assert!(pending.should_flush(5.0));
}

#[test]
fn pending_edits_retry_gets_a_fresh_debounce_window() {
    let mut pending = PendingEdits::new(1.0);
    pending.observe(
        &PageDiff {
            changed: vec!["a".to_string()],
            ..PageDiff::default()
        },
        0.0,
    );
    assert!(pending.should_flush(5.0));
    pending.waiting();
    pending.mark(5.0);
    assert!(!pending.should_flush(5.5));
    assert!(pending.should_flush(6.0));
}

#[test]
fn typing_debounce_is_deliberate() {
    const { assert!(ion_of_notes::ui::TYPING_DEBOUNCE_SECS >= 5.0) };
}

#[test]
fn typing_debounce_waits_five_seconds_of_quiet() {
    let mut pending = PendingEdits::typing();
    pending.mark(0.0);
    assert!(!pending.should_flush(4.9));
    assert!(pending.should_flush(5.0));
    pending.flushed();
    pending.observe(
        &PageDiff {
            changed: vec!["a".to_string()],
            ..PageDiff::default()
        },
        10.0,
    );
    assert!(!pending.should_flush(14.9));
    assert!(pending.should_flush(15.0));
}

#[test]
fn pending_edits_does_not_postpone_the_debounce_for_an_unchanged_diff() {
    let diff = PageDiff {
        changed: vec!["a".to_string()],
        ..PageDiff::default()
    };
    let mut pending = PendingEdits::new(0.25);
    pending.observe(&diff, 1.0);
    pending.observe(&diff, 1.2);
    assert!(pending.should_flush(1.25));
}

#[test]
fn search_retries_failures_and_only_caches_successful_versions() {
    let mut cache = SearchCache::default();
    assert!(cache.begin("road", 1, 0.0));
    assert!(!cache.begin("road", 1, 0.1));
    assert!(!cache.begin("latest", 1, 0.1));
    assert!(!cache.is_ready("road", 1));
    assert!(!cache.finish("road", 1, false, 0.2));
    assert!(!cache.begin("road", 1, 0.3));
    assert!(cache.begin("road", 1, 1.3));
    assert!(cache.finish("road", 1, true, 1.4));
    assert!(cache.is_ready("road", 1));
    assert!(!cache.is_ready("road", 2));
    assert!(cache.begin("road", 2, 1.5));
    assert!(!cache.finish("road", 1, true, 1.6));
    assert!(cache.finish("road", 2, true, 1.7));
    assert!(cache.is_ready("road", 2));
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_feature_exposes_the_screenshot_writer() {
    let _ = ion_of_notes::screenshot::color_image_to_rgba;
}

#[test]
fn page_patch_undo_restores_only_the_edited_page() {
    let mut workspace = Workspace::seed("undo");
    let page_id = "p-home".to_string();
    let before = workspace.page(&page_id).cloned().map(Box::new);
    let capture = UndoCapture::Page {
        page_id: page_id.clone(),
        page: before.clone(),
    };
    workspace.page_mut(&page_id).expect("page").title = "Changed".to_string();
    let entry = UndoEntry::from_capture(capture, &workspace).expect("change");

    entry.undo(&mut workspace);
    assert_eq!(
        workspace.page(&page_id).map(|page| page.title.clone()),
        before.map(|page| page.title.clone())
    );
    entry.redo(&mut workspace);
    assert_eq!(
        workspace.page(&page_id).map(|page| page.title.as_str()),
        Some("Changed")
    );
}

#[test]
fn unchanged_page_patch_produces_no_undo_entry() {
    let workspace = Workspace::seed("undo");
    let capture = UndoCapture::Page {
        page_id: "p-home".to_string(),
        page: workspace.page("p-home").cloned().map(Box::new),
    };
    assert!(UndoEntry::from_capture(capture, &workspace).is_none());
}

#[test]
fn sidebar_tree_rows_follow_expansion_and_skip_archived_pages() {
    let mut workspace = Workspace::seed("rows");
    let collapsed = visible_tree_rows(&workspace, &HashSet::new());
    assert!(collapsed.iter().any(|row| row.page_id == "p-projects"));
    assert!(!collapsed.iter().any(|row| row.page_id == "p-tasks"));

    let mut expanded = HashSet::new();
    expanded.insert("p-projects".to_string());
    let rows = visible_tree_rows(&workspace, &expanded);
    let task = rows
        .iter()
        .find(|row| row.page_id == "p-tasks")
        .expect("child row");
    assert_eq!(task.depth, 1);
    assert!(
        rows.iter()
            .any(|row| row.page_id == "p-projects" && row.has_children)
    );

    workspace.page_mut("p-start").expect("page").archived = true;
    let rows = visible_tree_rows(&workspace, &expanded);
    assert!(!rows.iter().any(|row| row.page_id == "p-start"));
}

#[test]
fn emoji_warmup_batches_cover_the_catalog_once() {
    let total = EMOJI.len();
    assert_eq!(warmup_batch(0, total, 48), Some(0..48));
    assert_eq!(
        warmup_batch(total - 10, total, 48),
        Some((total - 10)..total)
    );
    assert_eq!(warmup_batch(total, total, 48), None);
    assert_eq!(warmup_batch(0, 0, 48), None);
    assert_eq!(warmup_batch(0, total, 0), None);
}

#[test]
fn select_all_is_two_stage_inside_a_block() {
    // The first press leaves the event to the text editor.
    assert_eq!(select_all_stage(5, None, false), SelectAllStage::Text);
    assert_eq!(
        select_all_stage(5, Some((0, 4)), false),
        SelectAllStage::Text
    );
    assert_eq!(
        select_all_stage(5, Some((2, 5)), false),
        SelectAllStage::Text
    );
    // A full text selection, an empty block or an active page selection moves
    // to every block on the page.
    assert_eq!(
        select_all_stage(5, Some((0, 5)), false),
        SelectAllStage::Blocks
    );
    assert_eq!(
        select_all_stage(5, Some((5, 0)), false),
        SelectAllStage::Blocks
    );
    assert_eq!(select_all_stage(0, None, false), SelectAllStage::Blocks);
    assert_eq!(select_all_stage(5, None, true), SelectAllStage::Blocks);
}

#[test]
fn block_formats_toggle_without_changing_the_text_projection() {
    let mut block = Block::new("b1", BlockKind::Paragraph, "Hello world");
    for format in [
        BlockFormat::Bold,
        BlockFormat::Italic,
        BlockFormat::Underline,
        BlockFormat::Strikethrough,
        BlockFormat::Code,
    ] {
        assert!(!block_has_format(&block, format));
        toggle_block_format(&mut block, format);
        assert!(block_has_format(&block, format));
        assert_eq!(block.text, "Hello world");
        let joined: String = block
            .rich_text
            .iter()
            .map(|span| span.plain_text())
            .collect();
        assert_eq!(joined, "Hello world");
        toggle_block_format(&mut block, format);
        assert!(!block_has_format(&block, format));
    }
}

#[test]
fn common_kind_reports_a_shared_kind_or_none_for_a_mixed_selection() {
    let heading = Block::new("h", BlockKind::Heading2, "Title");
    let paragraph = Block::new("p", BlockKind::Paragraph, "Body");
    assert_eq!(
        common_kind(&[heading.clone(), Block::new("p2", BlockKind::Paragraph, "")]),
        None
    );
    assert_eq!(
        common_kind(&[paragraph, Block::new("p2", BlockKind::Paragraph, "")]),
        Some(BlockKind::Paragraph)
    );
    assert_eq!(common_kind(&[heading]), Some(BlockKind::Heading2));
    assert_eq!(common_kind(&[]), None);
}

#[test]
fn inline_text_formats_only_touch_the_selected_characters() {
    let mut block = Block::new("b1", BlockKind::Paragraph, "Hello world");
    toggle_text_format(&mut block, 0, 5, BlockFormat::Bold);
    assert!(text_has_format(&block, 0, 5, BlockFormat::Bold));
    assert!(!text_has_format(&block, 6, 11, BlockFormat::Bold));
    assert_eq!(block.text, "Hello world");
    let joined: String = block
        .rich_text
        .iter()
        .map(|span| span.plain_text())
        .collect();
    assert_eq!(joined, "Hello world");

    toggle_text_format(&mut block, 6, 11, BlockFormat::Italic);
    assert!(text_has_format(&block, 6, 11, BlockFormat::Italic));
    assert!(!text_has_format(&block, 0, 5, BlockFormat::Italic));

    // Toggling the same range again removes the annotation.
    toggle_text_format(&mut block, 0, 5, BlockFormat::Bold);
    assert!(!text_has_format(&block, 0, 5, BlockFormat::Bold));

    // A stale rich-text projection is replaced before formatting.
    block.rich_text.clear();
    toggle_text_format(&mut block, 0, 5, BlockFormat::Underline);
    assert!(text_has_format(&block, 0, 5, BlockFormat::Underline));
    assert_eq!(block.text, "Hello world");
}

#[test]
fn turn_into_menu_only_offers_renderable_kinds() {
    let kinds = turn_into_kinds();
    for kind in [
        BlockKind::Paragraph,
        BlockKind::Heading1,
        BlockKind::Heading2,
        BlockKind::Heading3,
        BlockKind::Heading4,
        BlockKind::Bulleted,
        BlockKind::Numbered,
        BlockKind::Todo,
        BlockKind::Toggle,
        BlockKind::Code,
        BlockKind::Quote,
        BlockKind::Callout,
        BlockKind::Divider,
    ] {
        assert!(kinds.contains(&kind), "missing {kind:?}");
    }
    for kind in [
        BlockKind::Table,
        BlockKind::TableRow,
        BlockKind::ChildPage,
        BlockKind::ColumnList,
        BlockKind::Column,
        BlockKind::Unsupported,
    ] {
        assert!(!kinds.contains(&kind), "unexpected {kind:?}");
    }
}

#[test]
fn rich_text_range_helpers_keep_the_rest_of_the_block_intact() {
    let mut block = Block::new("b1", BlockKind::Paragraph, "Hello world");

    set_text_color(&mut block, 0, 5, "red");
    assert_eq!(text_color(&block, 0, 5), Some("red".to_string()));
    assert_eq!(text_color(&block, 6, 11), Some("default".to_string()));
    assert_eq!(block.text, "Hello world");

    set_text_link(&mut block, 6, 11, "https://example.com");
    assert!(text_has_link(&block, 6, 11));
    assert!(!text_has_link(&block, 0, 5));

    mark_text_equation(&mut block, 0, 5);
    assert!(text_is_equation(&block, 0, 5));
    assert!(!text_is_equation(&block, 6, 11));

    clear_text_format(&mut block, 0, 11);
    assert_eq!(text_color(&block, 0, 5), Some("default".to_string()));
    assert!(!text_has_link(&block, 6, 11));
    assert!(!text_is_equation(&block, 0, 5));
    assert_eq!(block.text, "Hello world");
}

#[test]
fn block_reactions_toggle_for_the_selected_range() {
    let mut block = Block::new("b1", BlockKind::Paragraph, "Hello world");
    assert!(toggle_block_reaction(&mut block, 0, 5, "👍", "Local user"));
    assert_eq!(block.reactions.len(), 1);
    assert!(!toggle_block_reaction(&mut block, 0, 5, "👍", "Local user"));
    assert!(block.reactions.is_empty());
}

#[test]
fn snapshot_undo_restores_a_deleted_block() {
    let mut workspace = Workspace::seed("undo-delete");
    let before = UndoCapture::Snapshot(Box::new(workspace.clone()));
    let page = workspace.page_mut("p-home").expect("home");
    let block_id = page.blocks.first().expect("block").id.clone();
    page.blocks.retain(|block| block.id != block_id);
    assert!(
        !workspace
            .page("p-home")
            .expect("home")
            .blocks
            .iter()
            .any(|block| block.id == block_id)
    );
    let entry = UndoEntry::from_capture(before, &workspace).expect("undo entry");
    entry.undo(&mut workspace);
    assert!(
        workspace
            .page("p-home")
            .expect("home")
            .blocks
            .iter()
            .any(|block| block.id == block_id)
    );
}

#[test]
fn inline_shortcut_mapper_matches_the_documented_combos() {
    assert_eq!(
        inline_action(true, false, false, "b"),
        Some(InlineAction::Bold)
    );
    assert_eq!(
        inline_action(true, false, false, "i"),
        Some(InlineAction::Italic)
    );
    assert_eq!(
        inline_action(true, false, false, "u"),
        Some(InlineAction::Underline)
    );
    assert_eq!(
        inline_action(true, true, false, "s"),
        Some(InlineAction::Strikethrough)
    );
    assert_eq!(
        inline_action(true, true, false, "x"),
        Some(InlineAction::Strikethrough)
    );
    assert_eq!(
        inline_action(true, false, false, "e"),
        Some(InlineAction::Code)
    );
    assert_eq!(
        inline_action(true, true, false, "e"),
        Some(InlineAction::Equation)
    );
    assert_eq!(
        inline_action(true, true, false, "h"),
        Some(InlineAction::ColorPicker)
    );
    assert_eq!(
        inline_action(true, false, true, "\\"),
        Some(InlineAction::ClearFormatting)
    );
    assert_eq!(
        inline_action(true, false, false, "k"),
        Some(InlineAction::LinkPicker)
    );
    assert_eq!(
        inline_action(true, true, false, "m"),
        Some(InlineAction::CommentComposer)
    );
    assert_eq!(inline_action(false, false, false, "b"), None);
    assert_eq!(inline_action(true, false, true, "b"), None);
}

#[test]
fn comment_projection_caches_and_indexes_nested_blocks() {
    let mut ws = Workspace::seed("nested-projection");
    if let Some(page) = ws.page_mut("p-home")
        && let Some(first) = page.blocks.first_mut()
    {
        first
            .children
            .push(Block::new("nested-1", BlockKind::Paragraph, "Nested text"));
    }
    ws.blocks_changed();
    ws.comments.push(CommentDto {
        object: "comment".to_string(),
        id: "nested-comment".to_string(),
        parent: ParentDto::Block {
            block_id: "nested-1".to_string(),
        },
        discussion_id: "nested-discussion".to_string(),
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "nested-1".to_string(),
            start: 0,
            end: 6,
            ranges: Vec::new(),
        }),
        created_time: "Nov 30, 2026 10:00".to_string(),
        last_edited_time: "Nov 30, 2026 10:00".to_string(),
        created_by: UserRef::new("m-owner"),
        rich_text: vec![RichText::text("Nested comment")],
        attachments: Vec::new(),
        display_name: None,
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: vec![
            BlockReaction {
                emoji: "👍".to_string(),
                start: 0,
                end: 0,
                created_by: Some("m-owner".to_string()),
            },
            BlockReaction {
                emoji: "👍".to_string(),
                start: 0,
                end: 0,
                created_by: Some("m-guest".to_string()),
            },
        ],
    });
    let mut cache = CommentCache::default();
    let first = cache.get(&ws, "p-home", "m-owner");
    let second = cache.get(&ws, "p-home", "m-owner");
    assert!(
        Arc::ptr_eq(&first, &second),
        "an unchanged frame reuses the projection"
    );
    assert_eq!(first.counts.get("nested-1"), Some(&1));
    assert_eq!(first.threads_for_block("nested-1").len(), 1);
    let chip = &first.threads[0].comments[0].reaction_chips[0];
    assert_eq!(chip.count, 2);
    assert_eq!(chip.emoji, "👍");
    assert!(chip.mine);

    ws.comments[0].resolved = true;
    let third = cache.get(&ws, "p-home", "m-owner");
    assert!(
        !Arc::ptr_eq(&first, &third),
        "a resolved change rebuilds it"
    );
}

#[test]
fn comment_projection_orders_nested_block_threads_in_tree_order() {
    let mut ws = Workspace::seed("nested-order");
    if let Some(page) = ws.page_mut("p-home")
        && let Some(first) = page.blocks.first_mut()
    {
        first
            .children
            .push(Block::new("child-a", BlockKind::Paragraph, "Child"));
    }
    ws.blocks_changed();
    for (id, block) in [("late", "h6"), ("early", "child-a")] {
        ws.comments.push(CommentDto {
            object: "comment".to_string(),
            id: id.to_string(),
            parent: ParentDto::Block {
                block_id: block.to_string(),
            },
            discussion_id: format!("discussion-{id}"),
            property_id: None,
            anchor: Some(CommentAnchor {
                block_id: block.to_string(),
                start: 0,
                end: 2,
                ranges: Vec::new(),
            }),
            created_time: "Nov 30, 2026 10:00".to_string(),
            last_edited_time: "Nov 30, 2026 10:00".to_string(),
            created_by: UserRef::new("m-owner"),
            rich_text: vec![RichText::text(id)],
            attachments: Vec::new(),
            display_name: None,
            has_pending_attachments: false,
            resolved: false,
            read: false,
            muted: false,
            reactions: Vec::new(),
        });
    }
    let projection = build_page_comments(&ws, "p-home", "m-owner");
    let order: Vec<&str> = projection
        .threads
        .iter()
        .map(|thread| thread.discussion_id.as_str())
        .collect();
    assert_eq!(order, vec!["discussion-early", "discussion-late"]);
}

#[test]
fn comment_projection_handles_a_thousand_comments() {
    let mut ws = Workspace::seed("many-comments");
    for index in 0..1_000 {
        let discussion = format!("discussion-{index}");
        ws.comments.push(CommentDto {
            object: "comment".to_string(),
            id: format!("comment-{index}"),
            parent: ParentDto::Block {
                block_id: "h3".to_string(),
            },
            discussion_id: discussion,
            property_id: None,
            anchor: Some(CommentAnchor {
                block_id: "h3".to_string(),
                start: index % 20,
                end: index % 20 + 2,
                ranges: Vec::new(),
            }),
            created_time: format!("Nov 30, 2026 10:{:02}", index % 60),
            last_edited_time: format!("Nov 30, 2026 10:{:02}", index % 60),
            created_by: UserRef::new("m-owner"),
            rich_text: vec![RichText::text(format!("Comment {index}"))],
            attachments: Vec::new(),
            display_name: None,
            has_pending_attachments: false,
            resolved: false,
            read: false,
            muted: false,
            reactions: Vec::new(),
        });
    }
    let projection = build_page_comments(&ws, "p-home", "m-owner");
    assert_eq!(projection.threads.len(), 1_000);
    assert_eq!(projection.counts.get("h3"), Some(&1_000));
    assert_eq!(projection.marks.get("h3").map(Vec::len), Some(1_000));
}

#[test]
fn block_undo_patch_restores_only_the_edited_block() {
    let mut ws = Workspace::seed("block-undo");
    let before = ws.block("h3").unwrap().clone();
    let other_before = ws.block("h4").unwrap().clone();
    let capture = UndoCapture::Block {
        page_id: "p-home".to_string(),
        block_id: "h3".to_string(),
        block: Some(Box::new(before.clone())),
    };
    ws.block_mut("h3").unwrap().text = "Changed text".to_string();
    ws.block_mut("h4").unwrap().text = "Other changed".to_string();
    let entry = UndoEntry::from_capture(capture, &ws).expect("a block entry");
    entry.undo(&mut ws);
    assert_eq!(ws.block("h3").unwrap().text, before.text);
    assert_eq!(ws.block("h4").unwrap().text, "Other changed");
    entry.redo(&mut ws);
    assert_eq!(ws.block("h3").unwrap().text, "Changed text");
    assert_eq!(ws.block("h4").unwrap().text, "Other changed");
    assert!(ws.block("h4").unwrap() != &other_before);
}
#[test]
fn account_settings_are_searchable_in_their_own_section() {
    assert!(section_matches("user id", "Account", "Manage your profile"));
    assert!(visible_rows("Account", "support access").is_empty());
}

#[test]
fn notifications_find_each_channel_and_the_test_action() {
    for query in [
        "desktop attention",
        "send test notification",
        "in-app",
        "email",
        "workspace digest",
        "test email delivery",
    ] {
        assert!(section_matches(query, "Notifications", ""), "{query}");
    }
    assert!(visible_rows("Notifications", "connected apps").is_empty());
    assert_eq!(
        visible_rows("Notifications", "notifications").len(),
        rows_for("Notifications").len()
    );
}

#[test]
fn preferences_find_device_controls_and_format_dates_in_utc() {
    for query in [
        "spellchecker",
        "search in new tabs",
        "mobile",
        "date format",
        "time zone",
    ] {
        assert!(!visible_rows("Preferences", query).is_empty(), "{query}");
    }
    use ion_of_notes::ui::{DateStyle, DisplayTimeZone, format_timestamp_with};
    assert_eq!(
        format_timestamp_with(
            "2026-12-14T21:18:00-03:00",
            ion_of_notes::model::TimeFormat::Hour24,
            DateStyle::Iso,
            DisplayTimeZone::Utc
        ),
        "2026-12-15 00:18",
    );
}

#[test]
fn email_settings_expose_delivery_setup_without_placeholder_controls() {
    let rows = ion_of_notes::ui::rows_for("Notifications");
    assert!(rows.iter().any(|row| row.id == "email_delivery"));
    assert!(rows.iter().any(|row| row.id == "email_test"));
    assert!(!rows.iter().any(|row| row.id == "email_pages"));
}

#[test]
fn workspace_settings_search_exposes_general_people_and_sidebar_controls() {
    use ion_of_notes::ui::rows_for;
    let general = rows_for("General");
    assert!(general.iter().any(|row| row.id == "workspace_digest"));
    assert!(general.iter().any(|row| row.id == "danger_zone"));
    assert!(general.iter().any(|row| row.id == "workspace_id"));
    assert!(rows_for("People").iter().any(|row| row.id == "groups"));
    assert_eq!(rows_for("Sidebar")[0].id, "sidebar_presets");
    assert_eq!(rows_for("Sidebar").len(), 1);
}

#[test]
fn workspace_icon_is_searchable_as_an_image_setting() {
    let rows = ion_of_notes::ui::visible_rows("General", "upload an image");
    assert!(rows.iter().any(|row| row.id == "icon"));
}

#[test]
fn library_outline_keeps_filtered_children_visible_and_reveals_nested_rows() {
    let parent = ion_of_notes::model::Page::new("parent", "Parent", "");
    let mut child = ion_of_notes::model::Page::new("child", "Child", "");
    child.parent = Some(parent.id.clone());
    let pages = [&child, &parent];
    let mut expanded = std::collections::HashSet::new();
    let collapsed = ion_of_notes::ui::library_outline(&pages, &expanded);
    assert_eq!(collapsed.len(), 1);
    assert_eq!(collapsed[0].page.id, parent.id);
    assert!(collapsed[0].has_children);
    expanded.insert(parent.id.clone());
    let open = ion_of_notes::ui::library_outline(&pages, &expanded);
    assert_eq!(open[1].page.id, child.id);
    assert_eq!(open[1].depth, 1);
    let filtered = ion_of_notes::ui::library_outline(&[&child], &expanded);
    assert_eq!(filtered[0].depth, 0);
}

#[test]
fn cover_crop_preserves_proportions_and_drag_changes_only_vertical_focus() {
    let region = ion_of_notes::ui::cover_crop([1000, 800], egui::vec2(1000.0, 200.0), 0.5);
    assert_eq!(region.width(), 1.0);
    assert_eq!(region.height(), 0.25);
    assert_eq!(region.center().y, 0.5);
    let next = ion_of_notes::ui::drag_cover_focus(0.5, -150.0, 600.0);
    assert_eq!(next, 0.75);
    assert_eq!(ion_of_notes::ui::drag_cover_focus(next, -900.0, 600.0), 1.0);
    let wide = ion_of_notes::ui::cover_crop([1600, 200], egui::vec2(500.0, 200.0), 1.0);
    assert_eq!(wide.height(), 1.0);
    assert_eq!(wide.center().x, 0.5);
}

fn click_preview(
    render: &mut (impl FnMut(Vec<egui::Event>) -> egui::FullOutput + ?Sized),
    point: egui::Pos2,
) -> egui::FullOutput {
    let button = |pressed| egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![egui::Event::PointerMoved(point)]);
    render(vec![button(true)]);
    render(vec![button(false)]);
    render(vec![])
}

fn preview_page_title(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    let title = output
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), label))
        .find(|text| text.galley.mesh_bounds.height() > 20.0)
        .expect("page title");
    title.pos + title.galley.rect.center().to_vec2()
}

fn hover_preview(
    render: &mut impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    point: egui::Pos2,
) -> egui::FullOutput {
    render(vec![egui::Event::PointerMoved(point)]);
    render(vec![])
}

fn preview_has_text(output: &egui::FullOutput, label: &str) -> bool {
    text_shape(output.shapes.iter().map(|s| &s.shape), label).is_some()
}

fn preview_text(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    let shape = text_shape(output.shapes.iter().map(|s| &s.shape), label)
        .unwrap_or_else(|| panic!("missing visible text {label}"));
    shape.pos + shape.galley.rect.center().to_vec2()
}

fn preview_workspace_breadcrumb(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), label))
        .map(|shape| shape.pos + shape.galley.rect.center().to_vec2())
        .find(|point| (36.0..74.0).contains(&point.y))
        .unwrap_or_else(|| panic!("missing workspace breadcrumb {label}"))
}

#[test]
fn workspace_breadcrumb_reveals_remaining_pages_on_request() {
    let mut workspace = Workspace::new("Breadcrumb fixture");
    for i in 0..7 {
        workspace
            .add_page(Page::new(format!("branch-{i}"), format!("Branch {i}"), ""))
            .unwrap();
    }
    workspace.settings.landing_page = Some("branch-0".into());
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let menu = hover_preview(
        &mut render,
        preview_workspace_breadcrumb(&frame, "Breadcrumb fixture"),
    );
    let remaining = preview_text(&menu, "Show 2 more");
    let open = click_preview(&mut render, remaining);
    assert!(text_shape(open.shapes.iter().map(|s| &s.shape), "Show 2 more").is_none());
    assert!(open.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Branch 6")
            .is_some_and(|text| text.pos.x > remaining.x - 100.0)
    }));
}

#[test]
fn add_cover_inserts_a_gradient_and_change_opens_the_shared_picker_tabs() {
    let mut workspace = Workspace::new("Cover fixture");
    workspace
        .add_page(Page::new("cover-page", "Cover page", ""))
        .unwrap();
    workspace.settings.landing_page = Some("cover-page".into());
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let frame = hover_preview(&mut render, preview_page_title(&frame, "Cover page"));
    let covered = click_preview(
        &mut render,
        preview_text(&frame, &ion_of_notes::i18n::t("add_cover")),
    );
    let changed = click_preview(&mut render, preview_text(&covered, "Change cover"));
    for tab in ["Gallery", "Upload", "Link"] {
        preview_text(&changed, tab);
    }
}

#[test]
fn dragging_a_cover_previews_the_crop_and_cancel_and_save_are_distinct() {
    use base64::Engine as _;
    use egui::{Event, Modifiers, PointerButton, Rect, Shape, TextureId, pos2};
    use image::ImageEncoder as _;
    use ion_of_notes::model::{CoverDesign, ImageAsset};
    fn cover_mesh(shape: &Shape) -> Option<(Rect, Rect)> {
        match shape {
            Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
                let bounds = mesh.calc_bounds();
                (bounds.width() > 600.0 && bounds.height() > 150.0).then(|| {
                    let uv = mesh
                        .vertices
                        .iter()
                        .fold(Rect::NOTHING, |mut rect, vertex| {
                            rect.extend_with(vertex.uv);
                            rect
                        });
                    (bounds, uv)
                })
            }
            Shape::Vec(children) => children.iter().find_map(cover_mesh),
            _ => None,
        }
    }

    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&[120_u8; 64], 4, 4, image::ExtendedColorType::Rgba8)
        .unwrap();
    let mut workspace = Workspace::new("Crop fixture");
    let mut page = Page::new("image-page", "Crop page", "");
    page.cover_design = Some(CoverDesign::Image(Box::new(ImageAsset::custom_emoji(
        "test-cover",
        "Test",
        "image/png",
        base64::engine::general_purpose::STANDARD.encode(png),
        4,
        4,
    ))));
    workspace.add_page(page).unwrap();
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let crop = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|shape| cover_mesh(&shape.shape))
            .expect("cover image mesh")
    };
    let (bounds, original) = crop(&frame);
    let start = pos2(bounds.center().x, bounds.center().y + 40.0);
    let end = pos2(start.x + 34.0, start.y - 105.0);
    let drag = |render: &mut dyn FnMut(Vec<egui::Event>) -> egui::FullOutput,
                frame: &egui::FullOutput| {
        let editing = click_preview(render, preview_text(frame, "Reposition"));
        preview_text(&editing, "Save position");
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(start)]);
        render(vec![button(start, true)]);
        render(vec![Event::PointerMoved(start - egui::vec2(0.0, 12.0))]);
        render(vec![Event::PointerMoved(end)]);
        render(vec![button(end, false)]);
        render(vec![])
    };
    let preview = drag(&mut render, &frame);
    let (_, moved) = crop(&preview);
    assert!(
        moved.top() > original.top() + 0.05,
        "moved {moved:?}, original {original:?}"
    );
    assert_eq!(moved.x_range(), original.x_range());
    let canceled = click_preview(&mut render, preview_text(&preview, "Cancel"));
    assert_eq!(crop(&canceled).1, original);
    let preview = drag(&mut render, &canceled);
    let saved = click_preview(&mut render, preview_text(&preview, "Save position"));
    assert!((crop(&saved).1.top() - crop(&preview).1.top()).abs() < 0.002);
    assert!(crop(&saved).1.top() > original.top() + 0.05);
}

#[test]
fn library_disclosure_expands_children_and_the_source_opens_the_parent() {
    let mut workspace = Workspace::new("Library hierarchy fixture");
    let parent = Page::new("library-parent", "A library parent", "P");
    let mut child = Page::new("library-child", "A library child", "C");
    child.parent = Some(parent.id.clone());
    workspace.add_page(parent).unwrap();
    workspace.add_page(child).unwrap();
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let library = click_preview(
        &mut render,
        preview_text(&frame, &ion_of_notes::i18n::t("library")),
    );
    let parent_shape = library
        .shapes
        .iter()
        .find_map(|shape| {
            text_shape(std::iter::once(&shape.shape), "A library parent")
                .filter(|text| text.pos.x > 280.0)
        })
        .expect("Library parent row");
    assert!(!library.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "A library child")
            .is_some_and(|text| text.pos.x > 280.0)
    }));
    let toggle = egui::pos2(
        parent_shape.pos.x - 32.0,
        parent_shape.pos.y + parent_shape.galley.rect.center().y,
    );
    let expanded = click_preview(&mut render, toggle);
    let child = expanded
        .shapes
        .iter()
        .find_map(|shape| {
            text_shape(std::iter::once(&shape.shape), "A library child")
                .filter(|text| text.pos.x > 280.0)
        })
        .expect("Library child row");
    assert!(child.pos.x > parent_shape.pos.x);
    let source = expanded
        .shapes
        .iter()
        .find_map(|shape| {
            text_shape(std::iter::once(&shape.shape), "A library parent")
                .filter(|text| text.pos.x > 850.0)
        })
        .expect("clickable source");
    let opened = click_preview(
        &mut render,
        source.pos + source.galley.rect.center().to_vec2(),
    );
    assert!(opened.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "A library parent")
            .is_some_and(|text| text.pos.x > 250.0 && text.pos.y < 75.0)
    }));
}

#[test]
fn breadcrumb_opens_children_on_row_hover_and_click_navigates() {
    let mut workspace = Workspace::new("Hover menu fixture");
    let parent = Page::new("hover-parent", "Browse this branch", "");
    let mut child = Page::new("hover-child", "Nested hover destination", "");
    child.parent = Some(parent.id.clone());
    workspace.add_page(parent).unwrap();
    workspace.add_page(child).unwrap();
    let (_, mut render) = desktop_preview(workspace, 800.0);
    render(vec![]);
    let frame = render(vec![]);
    let menu = hover_preview(
        &mut render,
        preview_workspace_breadcrumb(&frame, "Hover menu fixture"),
    );
    let row = menu
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Browse this branch"))
        .find(|text| (75.0..190.0).contains(&text.pos.y) && text.pos.x > 250.0)
        .expect("breadcrumb menu row");
    let point = row.pos + row.galley.rect.center().to_vec2();
    assert!(frame_bounds(&menu, point).width() < 275.0);
    render(vec![egui::Event::PointerMoved(point)]);
    let hovered = render(vec![]);
    assert!(hovered.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Nested hover destination")
            .is_some_and(|text| text.pos.x > point.x + 120.0)
    }));
    let clicked = click_preview(&mut render, point);
    assert!(clicked.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Browse this branch")
            .is_some_and(|text| text.pos.y < 80.0 && text.pos.x > 300.0)
    }));
}

#[test]
fn the_cover_edge_centers_the_icon_above_page_actions() {
    use ion_of_notes::model::{CoverDesign, CoverGradient};
    let mut workspace = Workspace::new("Cover edge fixture");
    let mut page = Page::new("edge", "Icon placement", "X");
    page.cover_design = Some(CoverDesign::Gradient(CoverGradient {
        start: [10, 20, 30],
        end: [100, 110, 120],
        angle: 0,
    }));
    workspace.add_page(page).unwrap();
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let cover = frame
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.vertices.len() == 169 => Some(mesh.calc_bounds()),
            _ => None,
        })
        .expect("gradient cover");
    let icon = frame
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "X"))
        .find(|text| text.galley.mesh_bounds.height() > 20.0)
        .expect("page icon");
    let ink = icon.galley.mesh_bounds.translate(icon.pos.to_vec2());
    assert!(
        (ink.center().y - cover.bottom()).abs() <= 2.0,
        "icon {ink:?}, cover {cover:?}"
    );
    let frame = hover_preview(&mut render, ink.center());
    assert!(preview_text(&frame, &ion_of_notes::i18n::t("add_comment_action")).y > ink.bottom());
}

#[test]
fn library_side_peek_keeps_column_text_inside_the_table_pane() {
    let mut workspace = Workspace::new("Side peek fixture");
    let mut page = Page::new("side-page", "Inspect this page", "");
    page.updated_at = "Long timestamp in the Library row".into();
    workspace.add_page(page).unwrap();
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let library = click_preview(
        &mut render,
        preview_text(&frame, &ion_of_notes::i18n::t("library")),
    );
    let row = library
        .shapes
        .iter()
        .find_map(|shape| {
            text_shape(std::iter::once(&shape.shape), "Inspect this page")
                .filter(|text| text.pos.x > 280.0 && text.pos.y > 120.0)
        })
        .expect("Library row");
    click_preview(&mut render, row.pos + row.galley.rect.center().to_vec2());
    for _ in 0..14 {
        render(vec![]);
    }
    let peek = render(vec![]);
    let divider = peek
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment {
                points: [start, end],
                ..
            } if start.x == end.x
                && (650.0..1000.0).contains(&start.x)
                && end.y - start.y > 300.0 =>
            {
                Some(start.x)
            }
            _ => None,
        })
        .expect("side peek divider");
    let timestamp = peek
        .shapes
        .iter()
        .find(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                "Long timestamp in the Library row",
            )
            .is_some()
        })
        .expect("Library timestamp");
    assert!(timestamp.clip_rect.right() <= divider);
    let title = peek
        .shapes
        .iter()
        .find(|shape| {
            text_shape(std::iter::once(&shape.shape), "Inspect this page")
                .is_some_and(|text| text.pos.x > divider && text.galley.mesh_bounds.height() > 18.0)
        })
        .expect("side peek page title");
    assert!(title.clip_rect.left() >= divider);
}

#[test]
fn header_actions_are_revealed_by_hover_without_moving_the_title() {
    let mut workspace = Workspace::new("Header hover fixture");
    let page = Page::new("quiet-header", "Quiet page title", "X");
    workspace.add_page(page).unwrap();
    let (_, mut render) = desktop_preview(workspace, 830.0);
    render(vec![]);
    let frame = render(vec![]);
    let action = ion_of_notes::i18n::t("add_comment_action");
    assert!(text_shape(frame.shapes.iter().map(|s| &s.shape), &action).is_none());
    let title = frame
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Quiet page title"))
        .find(|text| text.galley.mesh_bounds.height() > 20.0)
        .expect("page title");
    let point = title.pos + title.galley.rect.center().to_vec2();
    render(vec![egui::Event::PointerMoved(point)]);
    let hovered = render(vec![]);
    let icon_action = preview_text(&hovered, &action);
    assert!(icon_action.y < point.y);
    let after = hovered
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Quiet page title"))
        .find(|text| text.galley.mesh_bounds.height() > 20.0)
        .unwrap();
    assert_eq!(title.pos, after.pos);
}

#[test]
fn heading_and_paragraph_gutter_buttons_center_on_the_first_line() {
    use egui_material_icons::icons::{ICON_ADD, ICON_MORE_VERT};
    let heading = "A wrapped heading with multiple lines ".repeat(5);
    let paragraph = "A wrapped paragraph with a smaller line box ".repeat(6);
    let mut workspace = Workspace::new("Editor gutter fixture");
    let mut page = Page::new("gutter-page", "Gutter sample", "");
    page.blocks = vec![
        Block::new("wrapped-heading", BlockKind::Heading1, &heading),
        Block::new("wrapped-paragraph", BlockKind::Paragraph, &paragraph),
    ];
    workspace.add_page(page).unwrap();
    let (_, mut render) = desktop_preview(workspace, 1000.0);
    render(vec![]);
    for body in [&heading, &paragraph] {
        let frame = render(vec![]);
        let text = text_shape(frame.shapes.iter().map(|s| &s.shape), body).expect("wrapped block");
        assert!(text.galley.rows.len() > 1);
        let expected = text.pos.y + text.galley.rows[0].rect().center().y;
        let hovered = hover_preview(&mut render, egui::pos2(text.pos.x + 6.0, expected));
        for glyph in [ICON_ADD, ICON_MORE_VERT] {
            assert!(
                hovered.shapes.iter().any(|shape| {
                    text_shape(std::iter::once(&shape.shape), glyph.codepoint).is_some_and(|text| {
                        ((text.pos.y + text.galley.mesh_bounds.center().y) - expected).abs() <= 1.0
                            && text.pos.x < 470.0
                    })
                }),
                "missing gutter glyph at line center {expected}"
            );
        }
    }
}

#[test]
fn people_places_the_invite_action_after_counted_tabs_and_opens_its_own_dialog() {
    let (_, mut render) = desktop_preview(Workspace::seed("People fixture"), 930.0);
    render(vec![]);
    let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    render(vec![
        egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key: egui::Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    let settings = render(vec![]);
    let people = click_preview(
        &mut render,
        preview_text(&settings, &ion_of_notes::i18n::t("people")),
    );
    let guests = preview_text(&people, "Guests");
    let members = preview_text(&people, "Members");
    let groups = preview_text(&people, "Groups");
    let add_members = preview_text(&people, "Add members");
    assert!(guests.x < members.x && members.x < groups.x);
    assert!(add_members.x - groups.x > 90.0);
    click_preview(&mut render, add_members);
    let dialog = render(vec![]);
    preview_text(&dialog, "Select role");
    preview_text(&dialog, "Message");
    let input = preview_text(&dialog, "Search names or emails");
    click_preview(&mut render, input);
    render(vec![egui::Event::Text("new-person@example.com".into())]);
    let form = render(vec![]);
    click_preview(&mut render, preview_text(&form, "Send invite"));
    let confirmation = render(vec![]);
    preview_text(&confirmation, "Workspace access saved");
}

#[test]
fn deleting_cross_block_text_removes_covered_rows_and_keeps_partial_edges() {
    let mut page = ion_of_notes::model::Page::new("p", "Page", "");
    page.blocks = [
        ("a", "before selected"),
        ("b", "fully selected"),
        ("c", ""),
        ("d", "selected after"),
    ]
    .into_iter()
    .map(|(id, text)| Block::new(id, BlockKind::Paragraph, text))
    .collect();
    let ranges = ion_of_notes::ui::block_text_ranges(&page.blocks, ("a", 7), ("d", 9));
    let deletion = ion_of_notes::ui::delete_cross_block_ranges(&mut page.blocks, ranges);
    assert!(deletion.structure_changed);
    assert_eq!(
        page.blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>(),
        ["before ", "after"]
    );
}

#[test]
fn appearance_opens_as_a_submenu_and_updates_only_the_current_document() {
    let mut workspace = Workspace::seed("Appearance fixture");
    let first = workspace.page_mut("p-home").unwrap();
    first.blocks = vec![Block::new("body-a", BlockKind::Paragraph, "Body sample A")];
    let second = workspace.page_mut("p-start").unwrap();
    second.blocks = vec![Block::new("body-b", BlockKind::Paragraph, "Body sample B")];
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let more = preview_text(&frame, "\u{e5d3}");
    click_preview(&mut render, more);
    let menu = render(vec![]);
    let appearance = ion_of_notes::i18n::t("appearance_layout");
    hover_preview(&mut render, preview_text(&menu, &appearance));
    let submenu = render(vec![]);
    click_preview(&mut render, preview_text(&submenu, "Small text"));
    let frame = render(vec![]);
    let sample = |output: &egui::FullOutput, label| {
        text_shape(output.shapes.iter().map(|shape| &shape.shape), label)
            .unwrap()
            .galley
            .mesh_bounds
            .height()
    };
    let smaller = sample(&frame, "Body sample A");
    click_preview(&mut render, preview_text(&frame, "Getting Started"));
    let second = render(vec![]);
    assert!(sample(&second, "Body sample B") > smaller);
}

#[test]
fn heading_rail_uses_distinct_markers_and_sticks_after_the_title_scrolls() {
    let mut workspace = Workspace::seed("Outline fixture");
    let page = workspace.page_mut("p-home").unwrap();
    page.show_toc = true;
    page.blocks = vec![
        Block::new("first", BlockKind::Heading1, "Topic"),
        Block::new("nested", BlockKind::Heading3, "Nested topic"),
    ];
    page.blocks.extend((0..45).map(|index| {
        Block::new(
            format!("paragraph-{index}"),
            BlockKind::Paragraph,
            "Scrollable body",
        )
    }));
    let (_, mut render) = desktop_preview(workspace, 760.0);
    render(vec![]);
    let before = render(vec![]);
    let markers = |frame: &egui::FullOutput| {
        frame
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::LineSegment {
                    points: [start, end],
                    ..
                } = clipped.shape
                    && start.x >= 1280.0
                    && end.x > start.x
                    && end.x - start.x <= 20.0
                    && (start.y - end.y).abs() < 0.1
                    && start.y > 90.0
                {
                    Some((start.y, end.x - start.x))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let before = markers(&before);
    assert_eq!(before.len(), 2);
    assert!(before[0].1 > before[1].1);
    render(vec![
        egui::Event::PointerMoved(egui::pos2(800.0, 400.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -400.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    for _ in 0..12 {
        render(vec![]);
    }
    let after = markers(&render(vec![]));
    assert_eq!(after.len(), 2);
    assert!(after[0].0 + 16.0 < before[0].0);
}

#[test]
fn icon_picker_upload_shrinks_without_moving_its_anchor() {
    let mut workspace = Workspace::seed("Picker height fixture");
    workspace.page_mut("p-home").unwrap().icon = "\u{1f680}".to_owned();
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let page = render(vec![]);
    let icon = page
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "\u{1f680}"))
        .max_by(|a, b| a.galley.size().y.total_cmp(&b.galley.size().y))
        .unwrap();
    click_preview(&mut render, icon.pos + icon.galley.rect.center().to_vec2());
    let picker = render(vec![]);
    let tab = preview_text(&picker, &ion_of_notes::i18n::ui_text("Upload"));
    let expanded = frame_bounds(&picker, tab);
    click_preview(&mut render, tab);
    let upload = render(vec![]);
    let compact = frame_bounds(
        &upload,
        preview_text(&upload, &ion_of_notes::i18n::ui_text("Upload")),
    );
    assert!(
        compact.height() + 40.0 < expanded.height(),
        "{expanded:?} -> {compact:?}"
    );
    assert!(
        compact.min.distance(expanded.min) < 1.0,
        "{expanded:?} -> {compact:?}"
    );
}

#[test]
fn title_bar_tab_ink_is_centered_vertically() {
    let mut workspace = Workspace::seed("Chrome fixture");
    workspace.page_mut("p-home").unwrap().title = "Centered tab".to_owned();
    let (_, mut render) = desktop_preview(workspace, 800.0);
    render(vec![]);
    let frame = render(vec![]);
    let middle = ion_of_notes::ui::window_controls_rect(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1320.0, 36.0),
    ))
    .center()
    .y;
    let tab = frame
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Centered tab"))
        .find(|text| text.pos.y < 36.0)
        .expect("document tab in the window bar");
    let ink_y = tab.pos.y + tab.galley.mesh_bounds.center().y;
    assert!((middle - ink_y).abs() < 2.0, "{middle} vs {ink_y}");
}

#[test]
fn breadcrumb_branches_stay_open_under_pointer_and_expire_after_leaving() {
    let mut workspace = Workspace::new("Exit menu fixture");
    let root = Page::new("root", "Breadcrumb branch", "");
    let mut child = Page::new("child", "Open descendant", "");
    child.parent = Some(root.id.clone());
    workspace.add_page(root).unwrap();
    workspace.add_page(child).unwrap();
    let (_, mut render) = desktop_preview(workspace, 800.0);
    render(vec![]);
    let frame = render(vec![]);
    let menu = hover_preview(
        &mut render,
        preview_workspace_breadcrumb(&frame, "Exit menu fixture"),
    );
    let root = menu
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Breadcrumb branch"))
        .find(|text| (75.0..190.0).contains(&text.pos.y) && text.pos.x > 250.0)
        .expect("root menu row");
    let branch = hover_preview(&mut render, root.pos + root.galley.rect.center().to_vec2());
    let descendant = preview_text(&branch, "Open descendant");
    let contains_branch = |frame: &egui::FullOutput| {
        text_shape(
            frame.shapes.iter().map(|shape| &shape.shape),
            "Open descendant",
        )
        .is_some()
    };
    hover_preview(&mut render, descendant);
    for _ in 0..25 {
        render(vec![]);
    }
    assert!(contains_branch(&render(vec![])));
    let outside = hover_preview(&mut render, egui::pos2(1100.0, 500.0));
    assert!(outside.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Private")
            .is_some_and(|text| text.pos.x > 250.0 && text.pos.y < 190.0)
    }));
    for _ in 0..25 {
        render(vec![]);
    }
    assert!(!render(vec![]).shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Private")
            .is_some_and(|text| text.pos.x > 250.0 && text.pos.y < 190.0)
    }));
}

#[test]
fn auxiliary_mouse_buttons_use_the_page_history() {
    let (_, mut render) = desktop_preview(Workspace::seed("Mouse fixture"), 800.0);
    render(vec![]);
    let frame = render(vec![]);
    click_preview(&mut render, preview_text(&frame, "Getting Started"));
    let navigate = |render: &mut dyn FnMut(Vec<egui::Event>) -> egui::FullOutput, button| {
        let pos = egui::pos2(1000.0, 240.0);
        for pressed in [true, false] {
            render(vec![egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        render(vec![])
    };
    preview_page_title(&navigate(&mut render, egui::PointerButton::Extra1), "Home");
    preview_page_title(
        &navigate(&mut render, egui::PointerButton::Extra2),
        "Getting Started",
    );
}

#[test]
fn a_sidebar_tab_switches_from_icon_to_label_when_selected() {
    let mut workspace = Workspace::seed("Sidebar tab fixture");
    workspace.settings.sidebar_layout.add_tab();
    let second = workspace.settings.sidebar_layout.tabs.last_mut().unwrap();
    second.title = "Team tab".to_owned();
    second.icon = Some("icon:settings".to_owned());
    workspace.settings.sidebar_layout.switch_tab("workspace");
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let first = render(vec![]);
    assert!(text_shape(first.shapes.iter().map(|shape| &shape.shape), "Team tab").is_none());
    let tab_icon = first
        .shapes
        .iter()
        .filter_map(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                egui_material_icons::icons::ICON_SETTINGS.codepoint,
            )
        })
        .find(|text| text.pos.x < 240.0 && (65.0..130.0).contains(&text.pos.y))
        .expect("inactive tab icon");
    click_preview(
        &mut render,
        tab_icon.pos + tab_icon.galley.rect.center().to_vec2(),
    );
    for _ in 0..15 {
        render(vec![]);
    }
    let active = render(vec![]);
    preview_text(&active, "Team tab");
}

#[test]
fn sidebar_presets_share_the_anchored_section_editor() {
    let (_, mut render) = desktop_preview(Workspace::seed("Preset editor fixture"), 930.0);
    render(vec![]);
    let modifiers = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    render(vec![
        egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key: egui::Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    let settings = render(vec![]);
    let sidebar = click_preview(
        &mut render,
        preview_text(&settings, &ion_of_notes::i18n::t("sidebar")),
    );
    let editor = click_preview(&mut render, preview_text(&sidebar, "New tab"));
    assert!(
        text_shape(
            editor.shapes.iter().map(|shape| &shape.shape),
            "Save changes"
        )
        .is_none()
    );
    assert!(text_shape(editor.shapes.iter().map(|shape| &shape.shape), "Cancel").is_none());
    let name = preview_text(&editor, "New preset");
    let optional = preview_text(&editor, "Optional");
    assert!(
        (name.y - optional.y).abs() < 3.0,
        "preset name and classification should share a row: {name:?} {optional:?}"
    );
    assert!(optional.x > name.x);
    let add = preview_text(&editor, "Add section");
    click_preview(&mut render, add);
    let menu = render(vec![]);
    let favorite = menu
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Favorites"))
        .find(|text| {
            (text.pos.x - add.x).abs() > 100.0 && text.pos.y > add.y && text.pos.y - add.y < 150.0
        })
        .expect("section picker is beside its trigger");
    let edited = click_preview(
        &mut render,
        favorite.pos + favorite.galley.rect.center().to_vec2(),
    );
    assert!(edited.shapes.iter().any(|shape| {
        text_shape(std::iter::once(&shape.shape), "Favorites")
            .is_some_and(|text| (add.x - 80.0..add.x + 100.0).contains(&text.pos.x))
    }));
    let saved = click_preview(&mut render, preview_text(&edited, "Save changes"));
    preview_text(&saved, "New preset");
    preview_text(&saved, "Optional");
}

#[test]
fn clicking_outside_the_new_block_menu_dismisses_it() {
    let mut workspace = Workspace::seed("Menu dismissal fixture");
    workspace.settings.landing_page = Some("p-home".into());
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let body = frame
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text().starts_with("Pages are grouped") => {
                Some(text)
            }
            _ => None,
        })
        .expect("editable text");
    let point = body.pos + body.galley.rect.center().to_vec2();
    let hovered = hover_preview(&mut render, point);
    let plus = hovered
        .shapes
        .iter()
        .filter_map(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                egui_material_icons::icons::ICON_ADD.codepoint,
            )
        })
        .find(|text| (text.pos.y - point.y).abs() < 20.0 && text.pos.x < point.x)
        .expect("block gutter plus");
    click_preview(&mut render, plus.pos + plus.galley.rect.center().to_vec2());
    preview_text(&render(vec![]), "Basic blocks");
    click_preview(&mut render, egui::pos2(1220.0, 600.0));
    let closed = render(vec![]);
    assert!(
        text_shape(
            closed.shapes.iter().map(|shape| &shape.shape),
            "Basic blocks"
        )
        .is_none()
    );
}

#[test]
fn sidebar_excludes_trashed_pages_and_ignores_hidden_children_for_disclosure() {
    let mut workspace = Workspace::new("Sidebar trash fixture");
    let root = Page::new("parent", "Parent", "");
    let mut child = Page::new("child", "Child in Trash", "");
    child.parent = Some(root.id.clone());
    workspace.add_page(root).unwrap();
    workspace.add_page(child).unwrap();
    let expanded = HashSet::from(["parent".into()]);
    assert_eq!(visible_tree_rows(&workspace, &expanded).len(), 2);
    workspace.trash_page("child");
    let rows = visible_tree_rows(&workspace, &expanded);
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].has_children);
}

#[test]
fn active_sidebar_tab_opens_actions_then_a_separate_rename_editor() {
    let mut workspace = Workspace::seed("Sidebar rename fixture");
    workspace.settings.sidebar_layout.add_tab();
    workspace
        .settings
        .sidebar_layout
        .tabs
        .last_mut()
        .unwrap()
        .title = "Work tab".into();
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let tab = preview_text(&frame, "Work tab");
    click_preview(&mut render, tab);
    let menu = render(vec![]);
    assert!(text_shape(menu.shapes.iter().map(|shape| &shape.shape), "Save changes").is_none());
    let rename = preview_text(&menu, "Rename");
    click_preview(&mut render, rename);
    let editor = render(vec![]);
    preview_text(&editor, "Save changes");
}

#[test]
fn sidebar_page_actions_and_child_editor_target_the_row() {
    let (_, mut render) = desktop_preview(Workspace::seed("Sidebar page action fixture"), 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let row = preview_text(&frame, "Getting Started");
    render(vec![egui::Event::PointerMoved(row)]);
    for pressed in [true, false] {
        render(vec![egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    let menu = render(vec![]);
    preview_text(&menu, &ion_of_notes::i18n::t("rename_page"));
    preview_text(&menu, "Open in side peek");
    click_preview(&mut render, egui::pos2(1050.0, 560.0));

    let hovered = hover_preview(&mut render, row);
    let ellipsis = hovered
        .shapes
        .iter()
        .filter_map(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                egui_material_icons::icons::ICON_MORE_HORIZ.codepoint,
            )
        })
        .find(|text| (text.pos.y - row.y).abs() < 20.0 && (150.0..250.0).contains(&text.pos.x))
        .expect("sidebar ellipsis");
    click_preview(
        &mut render,
        ellipsis.pos + ellipsis.galley.rect.center().to_vec2(),
    );
    preview_text(&render(vec![]), &ion_of_notes::i18n::t("rename_page"));
    click_preview(&mut render, egui::pos2(1050.0, 560.0));

    let open_draft = |render: &mut dyn FnMut(Vec<egui::Event>) -> egui::FullOutput| {
        render(vec![egui::Event::PointerMoved(row)]);
        let hovered = render(vec![]);
        let plus = hovered
            .shapes
            .iter()
            .filter_map(|shape| {
                text_shape(
                    std::iter::once(&shape.shape),
                    egui_material_icons::icons::ICON_ADD.codepoint,
                )
            })
            .find(|text| (text.pos.y - row.y).abs() < 20.0 && (150.0..250.0).contains(&text.pos.x))
            .expect("add child action");
        click_preview(render, plus.pos + plus.galley.rect.center().to_vec2());
        render(vec![])
    };
    let draft = open_draft(&mut render);
    preview_text(&draft, "New subpage");
    let abandoned = render(vec![egui::Event::Text("Abandoned child".to_owned())]);
    click_preview(&mut render, preview_text(&abandoned, "Cancel"));
    let after_cancel = render(vec![]);
    for label in ["Abandoned child", "Untitled", "New subpage"] {
        assert!(text_shape(after_cancel.shapes.iter().map(|shape| &shape.shape), label).is_none());
    }
    open_draft(&mut render);
    let named = render(vec![egui::Event::Text("Nested notes".to_owned())]);
    click_preview(&mut render, preview_text(&named, "Create page"));
    let editor = render(vec![]);
    preview_page_title(&editor, "Home");
    preview_page_title(&editor, "Nested notes");
}

#[test]
fn middle_button_autoscroll_moves_the_document_until_escape() {
    let mut workspace = Workspace::seed("Autoscroll fixture");
    let page = workspace.page_mut("p-home").unwrap();
    for index in 0..35 {
        page.blocks.push(Block::new(
            format!("overflow-{index}"),
            BlockKind::Paragraph,
            "Overflow content",
        ));
    }
    let (_, mut render) = desktop_preview(workspace, 800.0);
    render(vec![]);
    let before = preview_page_title(&render(vec![]), "Home");
    let origin = egui::pos2(750.0, 290.0);
    render(vec![egui::Event::PointerMoved(origin)]);
    for pressed in [true, false] {
        render(vec![egui::Event::PointerButton {
            pos: origin,
            button: egui::PointerButton::Middle,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    render(vec![egui::Event::PointerMoved(
        origin + egui::vec2(0.0, 45.0),
    )]);
    for _ in 0..8 {
        render(vec![]);
    }
    let moving = preview_page_title(&render(vec![]), "Home");
    assert!(moving.y < before.y - 15.0, "{before:?} -> {moving:?}");
    render(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    let stopped = preview_page_title(&render(vec![]), "Home");
    for _ in 0..6 {
        render(vec![]);
    }
    assert_eq!(preview_page_title(&render(vec![]), "Home"), stopped);
}

#[test]
fn legacy_workspace_switch_does_not_hide_library_from_sidebar_tabs() {
    let mut workspace = Workspace::seed("Library shortcut fixture");
    workspace.settings.sidebar_library = false;
    workspace.settings.sidebar_layout.initialize_shortcuts();
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let library = preview_text(&frame, &ion_of_notes::i18n::t("library"));
    assert!(library.x < 240.0);
    let opened = click_preview(&mut render, library);
    preview_text(&opened, "Recents");
}

#[test]
fn center_peek_can_open_the_current_document() {
    let mut workspace = Workspace::seed("Peek current fixture");
    let layout = &mut workspace.settings.sidebar_layout;
    layout.initialize_shortcuts();
    layout.add_tab();
    layout.add_shortcut("p-home", "Peek current document");
    let shortcut = layout
        .sections
        .iter_mut()
        .flat_map(|section| &mut section.shortcuts)
        .find(|shortcut| shortcut.label == "Peek current document")
        .unwrap();
    shortcut.open_in = ion_of_notes::model::ShortcutOpen::CenterPeek;
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let chip = frame
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Home"))
        .find(|text| text.pos.x < 240.0)
        .expect("sidebar page shortcut");
    click_preview(&mut render, chip.pos + chip.galley.rect.center().to_vec2());
    preview_page_title(&render(vec![]), "Home");
}

#[test]
fn switching_from_side_peek_to_center_does_not_draw_the_editor_twice() {
    let mut workspace = Workspace::seed("Switch peek fixture");
    let layout = &mut workspace.settings.sidebar_layout;
    layout.initialize_shortcuts();
    layout.add_tab();
    layout.add_shortcut("p-home", "Peek current document");
    let shortcut = layout
        .sections
        .iter_mut()
        .flat_map(|section| &mut section.shortcuts)
        .find(|shortcut| shortcut.label == "Peek current document")
        .unwrap();
    shortcut.open_in = ion_of_notes::model::ShortcutOpen::SidePeek;
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let chip = frame
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Home"))
        .find(|text| text.pos.x < 240.0)
        .expect("sidebar page shortcut");
    click_preview(&mut render, chip.pos + chip.galley.rect.center().to_vec2());
    for _ in 0..15 {
        render(vec![]);
    }
    let peek = render(vec![]);
    let modes = click_preview(&mut render, preview_text(&peek, "Switch peek mode"));
    click_preview(&mut render, preview_text(&modes, "Center peek"));
    preview_page_title(&render(vec![]), "Home");
}

fn wait_for_document_title(
    render: &mut impl FnMut(Vec<egui::Event>) -> egui::FullOutput,
    title: &str,
) -> egui::FullOutput {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let output = render(vec![]);
        if output
            .shapes
            .iter()
            .filter_map(|shape| text_shape(std::iter::once(&shape.shape), title))
            .any(|text| text.galley.mesh_bounds.height() > 20.0)
        {
            return output;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "workspace did not show {title}"
        );
        std::thread::yield_now();
    }
}

#[test]
fn switching_workspaces_clears_the_previous_save_confirmation() {
    use ion_of_notes::model::WorkspaceCatalog;
    use std::time::{Duration, Instant};

    let mut first = Workspace::seed("Source workspace");
    first.settings.landing_page = Some("p-home".into());
    first.page_mut("p-home").unwrap().title = "Source title".into();
    let mut second = Workspace::seed("Destination workspace");
    second.settings.id = "save-status-destination".into();
    second.settings.landing_page = Some("p-home".into());
    second.page_mut("p-home").unwrap().title = "Destination title".into();
    let mut catalog = WorkspaceCatalog::new(first.clone());
    catalog.add(second);
    assert!(catalog.switch(&first.settings.id));

    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(first.clone()),
    )));
    let (_, mut render, app) = desktop_test_frame(
        first,
        egui::vec2(1320.0, 930.0),
        Some(catalog),
        client,
        false,
    );
    render(vec![]);
    let first_frame = render(vec![]);
    click_preview(
        &mut render,
        preview_page_title(&first_frame, "Source title"),
    );
    let edited = render(vec![
        egui::Event::Key {
            key: egui::Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::Text(" edited".into()),
    ]);
    preview_page_title(&edited, "Source title edited");
    let shows_saved = |output: &egui::FullOutput| {
        text_shape(
            output.shapes.iter().map(|shape| &shape.shape),
            "Local changes saved.",
        )
        .is_some()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !shows_saved(&render(vec![])) {
        assert!(
            Instant::now() < deadline,
            "source workspace never confirmed the write"
        );
        std::thread::yield_now();
    }
    assert!(
        app.borrow_mut()
            .activate_local_workspace("save-status-destination")
    );
    let destination = wait_for_document_title(&mut render, "Destination title");
    assert!(
        !shows_saved(&destination),
        "source workspace confirmation leaked"
    );
}

#[test]
fn switching_workspaces_clears_search_filters() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::model::WorkspaceCatalog;

    let first = Workspace::seed("Source workspace");
    let mut second = Workspace::seed("Destination workspace");
    second.settings.id = "search-destination".into();
    second.settings.landing_page = Some("p-home".into());
    second.page_mut("p-home").unwrap().title = "Destination home".into();
    let mut page = Page::new("destination-result", "Destination document", "");
    page.blocks[0] = Block::new(
        "destination-result-b0",
        BlockKind::Paragraph,
        "quartzneedle",
    );
    second.add_page(page).unwrap();
    let mut catalog = WorkspaceCatalog::new(first.clone());
    let first_id = first.settings.id.clone();
    catalog.add(second);
    assert!(catalog.switch(&first_id));

    let (_, mut render, app) = desktop_preview_with_catalog(first, 930.0, Some(catalog));
    let key = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    let shortcut = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    render(vec![]);
    render(vec![]);
    render(vec![
        Event::PointerMoved(egui::pos2(400.0, 40.0)),
        Event::ModifiersChanged(shortcut),
        key(Key::K, true, shortcut),
    ]);
    render(vec![
        Event::ModifiersChanged(Modifiers::NONE),
        key(Key::K, false, Modifiers::NONE),
    ]);
    let search = render(vec![]);
    click_preview(&mut render, preview_text(&search, "Aa  Title only"));
    render(vec![key(Key::Escape, true, Modifiers::NONE)]);
    render(vec![key(Key::Escape, false, Modifiers::NONE)]);

    assert!(
        app.borrow_mut()
            .activate_local_workspace("search-destination")
    );

    wait_for_document_title(&mut render, "Destination home");

    render(vec![
        Event::PointerMoved(egui::pos2(400.0, 40.0)),
        Event::ModifiersChanged(shortcut),
        key(Key::K, true, shortcut),
    ]);
    render(vec![
        Event::ModifiersChanged(Modifiers::NONE),
        key(Key::K, false, Modifiers::NONE),
    ]);
    render(vec![]);
    render(vec![Event::Text("quartzneedle".into())]);
    let results = render(vec![]);
    let result = results
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Destination document"))
        .any(|text| text.pos.x > 200.0);
    assert!(
        result,
        "the new workspace should match text outside page titles"
    );
}

#[test]
fn desktop_routes_owned_command_families_to_typed_handlers() {
    let commands = include_str!("../src/ui/commands.rs");
    for (wrapper, ty, module) in [
        ("Ai", "AiCommand", include_str!("../src/ui/apply/ai.rs")),
        (
            "Search",
            "SearchCommand",
            include_str!("../src/ui/apply/search.rs"),
        ),
        (
            "Server",
            "ServerCommand",
            include_str!("../src/ui/apply/server.rs"),
        ),
    ] {
        assert!(commands.contains(&format!("{wrapper}({ty})")));
        assert!(module.contains(&format!("command: {ty}")));
    }
}

#[test]
fn rendering_borrows_assets_and_ai_payloads_outside_the_general_frame_view() {
    let view = include_str!("../src/ui/view.rs");
    let picker = include_str!("../src/ui/page_icon.rs");
    assert!(!view.contains("assets: Arc"));
    assert!(!view.contains("ai: AiView"));
    assert!(view.contains("models: &'a [String]"));
    assert!(picker.contains("assets: &[ImageAsset]"));
}

#[test]
fn sidebar_keeps_layout_separate_from_interaction_modules() {
    let facade = include_str!("../src/ui/render/sidebar.rs");
    for module in [
        "shortcuts",
        "drag_drop",
        "customize",
        "tabs",
        "page_tree",
        "footer",
    ] {
        assert!(facade.contains(&format!("mod {module};")));
    }
    assert!(!facade.contains("fn nearest_drop_target"));
    assert!(!facade.contains("fn render_sidebar_page_row"));
}

#[test]
fn settings_does_not_own_account_operation_state() {
    let root = include_str!("../src/ui/app.rs");
    let account = include_str!("../src/ui/account.rs");
    let shell = include_str!("../src/ui/apply/account.rs");
    assert!(!root.contains("struct SettingsState"));
    assert!(root.contains("account: super::account::AccountController"));
    assert!(account.contains("impl AccountController"));
    assert!(!shell.contains(".slot"));
}

#[test]
fn reviewed_desktop_surfaces_use_layout_tokens_and_themed_errors() {
    for (source, forbidden) in [
        (
            include_str!("../src/ui/render/library.rs"),
            "add_space(40.0)",
        ),
        (
            include_str!("../src/ui/dialogs/settings_pages/imports.rs"),
            "add_space(12.0)",
        ),
        (
            include_str!("../src/ui/dialogs/settings_pages/workspace.rs"),
            "set_width(260.0)",
        ),
        (
            include_str!("../src/ui/render/sidebar/page_tree.rs"),
            "set_width(220.0)",
        ),
        (
            include_str!("../src/ui/dialogs/settings_pages/account.rs"),
            "360.0_f32.min",
        ),
        (
            include_str!("../src/ui/dialogs/settings_pages/dictionaries.rs"),
            "420.0_f32.min",
        ),
        (
            include_str!("../src/ui/dialogs/sharing.rs"),
            "from_rgb(224, 108, 108)",
        ),
        (
            include_str!("../src/ui/render/chrome.rs"),
            "from_rgb(224, 108, 108)",
        ),
    ] {
        assert!(!source.contains(forbidden), "inline UI style: {forbidden}");
    }
}

#[test]
fn shared_controls_own_menu_and_icon_interaction() {
    let controls = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/widgets/controls.rs"),
    )
    .expect("shared control implementations");
    assert!(controls.contains("fn action_button"));
    assert!(controls.contains("fn menu_button"));
    assert!(controls.contains("fn labeled_icon_button"));
    assert!(controls.contains("response.has_focus()"));
    assert!(controls.contains("response.is_pointer_button_down_on()"));
}

#[test]
fn reviewed_dialogs_use_shared_surface_sizing_and_dismissal() {
    let account = include_str!("../src/ui/dialogs/settings_pages/account.rs");
    let dictionary = include_str!("../src/ui/dialogs/settings_pages/dictionaries.rs");
    let workspace = include_str!("../src/ui/dialogs/workspace.rs");
    for dialog in [account, dictionary] {
        assert!(dialog.contains("form_dialog("));
    }
    assert!(workspace.contains("clicked_outside("));
}

#[test]
fn settings_form_components_keep_labels_and_credential_handling_together() {
    let forms = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/widgets/forms.rs"),
    )
    .expect("shared form components");
    let server = include_str!("../src/ui/dialogs/settings_pages/server.rs");
    let dictionaries = include_str!("../src/ui/dialogs/settings_pages/dictionaries.rs");
    assert!(forms.contains("fn setting_row"));
    assert!(forms.contains(".labelled_by("));
    assert!(forms.contains(".clear_undoer()"));
    assert!(server.contains("form_field("));
    assert!(dictionaries.contains("form_field("));
}

#[test]
fn library_and_sidebar_share_page_labels_and_title_truncation() {
    let library = include_str!("../src/ui/render/library.rs");
    let sidebar = include_str!("../src/ui/render/sidebar/page_tree.rs");
    for surface in [library, sidebar] {
        assert!(surface.contains("paint_navigation_label("));
        assert!(surface.contains("paint_page_icon("));
        assert!(surface.contains("name_navigation_row("));
    }
}

#[test]
fn library_disclosure_answers_accessible_activation_at_both_viewport_widths() {
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};
    for width in [760.0, 1320.0] {
        let mut workspace = Workspace::new("Library accessibility");
        let parent = Page::new("accessible-parent", "Reports", "P");
        let mut child = Page::new("accessible-child", "April detail", "C");
        child.parent = Some(parent.id.clone());
        workspace.add_page(parent).unwrap();
        workspace.add_page(child).unwrap();
        let (ctx, mut render, _) = desktop_preview_at(workspace, egui::vec2(width, 830.0), None);
        ctx.enable_accesskit();
        render(vec![]);
        let initial = render(vec![]);
        let library = click_preview(
            &mut render,
            preview_text(&initial, &ion_of_notes::i18n::t("library")),
        );
        let update = library
            .platform_output
            .accesskit_update
            .expect("Library accessibility tree");
        let (id, node) = update
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == Role::Button && node.label() == Some("Expand subpages")
            })
            .expect("named, collapsed Library disclosure");
        assert_eq!(node.is_expanded(), Some(false));
        render(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: *id,
            data: None,
        })]);
        let expanded = render(vec![]);
        assert!(expanded.shapes.iter().any(|shape| {
            text_shape(std::iter::once(&shape.shape), "April detail")
                .is_some_and(|text| text.pos.x > 270.0)
        }));
        let update = expanded
            .platform_output
            .accesskit_update
            .expect("expanded Library tree");
        assert!(update.nodes.iter().any(|(_, node)| {
            node.role() == Role::Button
                && node.label() == Some("Collapse subpages")
                && node.is_expanded() == Some(true)
        }));
    }
}

#[test]
fn commit_report_preserves_acknowledged_pages_and_failed_request() {
    use ion_of_notes::ui::{CommitFailure, execute_plan_report};

    let workspace = Workspace::seed("x");
    let first = workspace.pages[0].id.clone();
    let last = workspace.pages[1].id.clone();
    let api = RecordingApi {
        ..RecordingApi::default()
    };
    let outcome = execute_plan_report(
        &mut Client::new(api.clone()),
        &workspace,
        &CommitPlan::Update(vec![first.clone(), "rejected".into(), last]),
    );
    assert_eq!(outcome.committed, vec![first]);
    assert!(matches!(
        outcome.failure,
        Some(CommitFailure::MissingPage { page_id }) if page_id == "rejected"
    ));
    assert_eq!(api.requests.lock().unwrap().len(), 1);

    let rejected = workspace.pages[0].id.clone();
    let api = RecordingApi {
        reject_path: Some(format!("/api/v2/pages/{rejected}")),
        ..RecordingApi::default()
    };
    let outcome = execute_plan_report(
        &mut Client::new(api),
        &workspace,
        &CommitPlan::Update(vec![rejected.clone()]),
    );
    assert!(outcome.committed.is_empty());
    assert!(matches!(
        outcome.failure,
        Some(CommitFailure::Request { page_id: Some(id), source })
            if id == rejected && source.to_string().contains("write rejected")
    ));
}

#[test]
fn close_flushes_pending_typing_before_the_debounce_elapses() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::CatalogWriter;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::sync::Arc;
    use std::sync::mpsc::TryRecvError;
    use std::time::Duration;

    let folder = common::temp_dir("immediate-close");
    let catalog_path = folder.join("workspaces.json");
    let workspace = Workspace::seed("Workspace before immediate close");
    let catalog = WorkspaceCatalog::new(workspace.clone());
    let (writer, catalog_entered, catalog_release) = common::controlled_catalog_writer();
    let catalog_writer: Arc<dyn CatalogWriter> = writer;
    let (store, writing, store_release) = common::controlled_workspace_store();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
        workspace.clone(),
        store,
    ))));
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog_writer(
        &creation,
        None,
        client,
        workspace,
        Some(catalog),
        Some(catalog_path.clone()),
        catalog_writer,
    );
    app.open_server_login("http://127.0.0.1:1".into());
    ion_of_notes::i18n::set_locale("en");
    let clock = std::cell::Cell::new(0.0);
    let close_requested = std::cell::Cell::new(false);
    let mut render = |events| {
        clock.set(clock.get() + 0.25);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1320.0, 930.0),
            )),
            events,
            time: Some(clock.get()),
            ..Default::default()
        };
        if close_requested.replace(false) {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let server_settings = render(vec![]);
    click_preview(&mut render, preview_text(&server_settings, "General"));
    let general = render(vec![]);
    let name = general
        .shapes
        .iter()
        .filter_map(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                "Workspace before immediate close",
            )
        })
        .find(|text| text.pos.x > 350.0 && text.pos.y > 100.0)
        .expect("workspace name input");
    click_preview(&mut render, name.pos + name.galley.rect.center().to_vec2());
    let select_all = egui::Modifiers {
        ctrl: true,
        command: true,
        ..egui::Modifiers::NONE
    };
    render(vec![
        egui::Event::ModifiersChanged(select_all),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: select_all,
        },
        egui::Event::Text("Workspace after immediate close".into()),
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    let edited_at = clock.get();
    close_requested.set(true);
    let closing = render(vec![]);
    assert!(
        clock.get() - edited_at < ion_of_notes::ui::TYPING_DEBOUNCE_SECS,
        "the close request should arrive before the debounce elapses"
    );
    assert!(
        closing.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    );
    let written = writing
        .recv_timeout(Duration::from_secs(5))
        .expect("closing before the debounce must queue the edited snapshot");
    assert_eq!(
        written.name, "Workspace after immediate close",
        "close must flush the pending edit"
    );
    assert!(
        matches!(catalog_entered.try_recv(), Err(TryRecvError::Empty)),
        "catalog publication must wait for the durable workspace acknowledgment"
    );
    store_release.send(Ok(())).unwrap();
    let mut proposed = None;
    for _ in 0..2000 {
        let _ = render(vec![]);
        match catalog_entered.try_recv() {
            Ok(catalog) => {
                proposed = Some(catalog);
                break;
            }
            Err(TryRecvError::Empty) => std::thread::yield_now(),
            Err(TryRecvError::Disconnected) => panic!("catalog writer disconnected"),
        }
    }
    let proposed = proposed.expect("catalog publication did not start after acknowledgment");
    assert_eq!(
        proposed.active().unwrap().name,
        "Workspace after immediate close"
    );
    catalog_release.send(Ok(())).unwrap();
    let mut closed = false;
    for _ in 0..2000 {
        let output = render(vec![]);
        if output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close)
        {
            closed = true;
            break;
        }
        std::thread::yield_now();
    }
    assert!(
        closed,
        "close did not complete after catalog acknowledgment; pending={:?}",
        app.pending_departure_reason()
    );
    common::remove(&catalog_path);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn structural_save_keeps_frames_responsive_and_close_has_a_deadline() {
    use egui::accesskit::{Action, ActionRequest, TreeId};
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::time::{Duration, Instant};

    let folder = common::temp_dir("structural-close");
    let catalog_path = folder.join("workspaces.json");
    let workspace = Workspace::seed("Workspace before the edit");
    let catalog = WorkspaceCatalog::new(workspace.clone());
    ion_of_notes::store::save_catalog(&catalog_path, &catalog).unwrap();

    let (store, release) = common::paused_workspace_store();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
        workspace.clone(),
        store,
    ))));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
        &creation,
        None,
        client,
        workspace,
        Some(catalog),
        Some(catalog_path.clone()),
    );
    app.open_server_login("http://127.0.0.1:1".into());
    ion_of_notes::i18n::set_locale("en");
    let clock = std::cell::Cell::new(0.0);
    let close_requested = std::cell::Cell::new(false);
    let mut render = |events| {
        clock.set(clock.get() + 0.25);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1320.0, 930.0),
            )),
            events,
            time: Some(clock.get()),
            ..Default::default()
        };
        if close_requested.replace(false) {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let server_settings = render(vec![]);
    click_preview(&mut render, preview_text(&server_settings, "General"));
    let general = render(vec![]);
    let name = general
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "Workspace before the edit"))
        .find(|text| text.pos.x > 350.0 && text.pos.y > 100.0)
        .expect("workspace name input");
    click_preview(&mut render, name.pos + name.galley.rect.center().to_vec2());
    let select_all = egui::Modifiers {
        ctrl: true,
        command: true,
        ..egui::Modifiers::NONE
    };
    render(vec![
        egui::Event::ModifiersChanged(select_all),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: select_all,
        },
        egui::Event::Text("Workspace after the edit".into()),
    ]);
    render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
    // Wait out the typing debounce (5.0s) so the snapshot save starts.
    for _ in 0..24 {
        render(vec![]);
    }
    // A newly opened toast measures its content before egui paints it.
    render(vec![]);
    let saving = render(vec![]);
    preview_text(&saving, "Saving local changes…");
    let read_catalog = || -> WorkspaceCatalog {
        serde_json::from_slice(&std::fs::read(&catalog_path).unwrap()).unwrap()
    };
    assert_eq!(
        read_catalog().active().unwrap().name,
        "Workspace before the edit"
    );

    close_requested.set(true);
    let pending = render(vec![]);
    assert!(
        pending.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    );
    clock.set(clock.get() + 31.0);
    let failed = render(vec![]);
    assert!(
        !failed.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close)
    );
    let (keep, _) = failed
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .find(|(_, node)| node.label() == Some("Keep editing"))
        .expect("a timed-out close must offer recovery");
    render(vec![egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: keep,
        data: None,
    })]);

    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while read_catalog().active().unwrap().name != "Workspace after the edit" {
        render(vec![]);
        assert!(
            Instant::now() < deadline,
            "the acknowledged snapshot did not reach the catalog"
        );
        std::thread::yield_now();
    }
    close_requested.set(true);
    let mut output = render(vec![]);
    while !output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Close)
    {
        output = render(vec![]);
        assert!(
            Instant::now() < deadline,
            "the recovered workspace remained open"
        );
        std::thread::yield_now();
    }
    common::remove(&catalog_path);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn catalog_publication_keeps_frames_responsive_and_close_waits() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::CatalogWriter;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let folder = common::temp_dir("catalog-publication-ui");
    let catalog_path = folder.join("workspaces.json");
    let app_catalog_path = catalog_path.clone();
    let (writer, catalog_entered, catalog_release) = common::controlled_catalog_writer();
    let catalog_writer: Arc<dyn CatalogWriter> = writer;
    let (store, writing, store_release) = common::controlled_workspace_store();
    let (frame_heartbeat, frames) = mpsc::sync_channel(1);
    let (close_request, close_requests) = mpsc::channel();
    let (close_result, close_results) = mpsc::channel();
    let (finished, finish) = mpsc::channel();

    let desktop = std::thread::spawn(move || {
        let workspace = Workspace::seed("Workspace before catalog publication");
        let catalog = WorkspaceCatalog::new(workspace.clone());
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
            workspace.clone(),
            store,
        ))));
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog_writer(
            &creation,
            None,
            client,
            workspace,
            Some(catalog),
            Some(app_catalog_path),
            catalog_writer,
        );
        app.open_server_login("http://127.0.0.1:1".into());
        let clock = std::cell::Cell::new(0.0);
        let close_requested = std::cell::Cell::new(false);
        let mut render = |events| {
            clock.set(clock.get() + 0.25);
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1320.0, 930.0),
                )),
                events,
                time: Some(clock.get()),
                ..Default::default()
            };
            if close_requested.replace(false) {
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .events
                    .push(egui::ViewportEvent::Close);
            }
            let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            output.textures_delta.clear();
            output
        };
        render(vec![]);
        let server_settings = render(vec![]);
        click_preview(&mut render, preview_text(&server_settings, "General"));
        let general = render(vec![]);
        let name = general
            .shapes
            .iter()
            .filter_map(|shape| {
                text_shape(
                    std::iter::once(&shape.shape),
                    "Workspace before catalog publication",
                )
            })
            .find(|text| text.pos.x > 350.0 && text.pos.y > 100.0)
            .expect("workspace name input");
        click_preview(&mut render, name.pos + name.galley.rect.center().to_vec2());
        let select_all = egui::Modifiers {
            ctrl: true,
            command: true,
            ..egui::Modifiers::NONE
        };
        render(vec![
            egui::Event::ModifiersChanged(select_all),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: select_all,
            },
            egui::Event::Text("Workspace after catalog publication".into()),
        ]);
        render(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        render(vec![]);
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let _ = frame_heartbeat.try_send(());
            let asked_to_close = close_requests.try_recv().is_ok();
            if asked_to_close {
                close_requested.set(true);
            }
            let output = render(vec![]);
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            if asked_to_close {
                close_result
                    .send((
                        commands.contains(&egui::ViewportCommand::CancelClose),
                        commands.contains(&egui::ViewportCommand::Close),
                    ))
                    .unwrap();
            }
            if commands.contains(&egui::ViewportCommand::Close) {
                finished.send(()).unwrap();
                return;
            }
            assert!(
                Instant::now() < deadline,
                "catalog publication kept the desktop loop busy"
            );
            std::thread::yield_now();
        }
    });

    writing
        .recv_timeout(Duration::from_secs(5))
        .expect("structural edit reached storage");
    store_release.send(Ok(())).unwrap();
    let proposed = catalog_entered
        .recv_timeout(Duration::from_secs(5))
        .expect("catalog publication started");
    assert_eq!(
        proposed.active().unwrap().name,
        "Workspace after catalog publication"
    );
    while frames.try_recv().is_ok() {}
    frames
        .recv_timeout(Duration::from_secs(2))
        .expect("a frame did not complete while catalog publication was held");
    close_request.send(()).unwrap();
    let (canceled, closed) = close_results
        .recv_timeout(Duration::from_secs(2))
        .expect("close request was not handled while publication was held");
    assert!(
        canceled && !closed,
        "close skipped pending catalog publication"
    );
    catalog_release.send(Ok(())).unwrap();
    finish
        .recv_timeout(Duration::from_secs(5))
        .expect("desktop did not close after catalog publication");
    desktop.join().unwrap();
    common::remove(&catalog_path);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn viewport_close_waits_for_a_queued_local_write() {
    use ion_of_notes::app::DesktopApi;
    use std::time::{Duration, Instant};

    let (store, release) = common::paused_workspace_store();
    let workspace = Workspace::seed("Close while saving");
    let mut server = WorkspaceServer::with_store(workspace, store);
    server.enable_async_persistence();
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let mut page = client.get_page("p-home").unwrap();
    page.title = "Last edit before close".into();
    client.update_page(&page).unwrap();
    let workspace = client.workspace().unwrap();

    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |close: bool| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(960.0, 640.0),
            )),
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .unwrap()
            .commands
    };

    let requested = render(true);
    let still_waiting = render(false);
    release.send(()).unwrap();
    assert!(requested.contains(&egui::ViewportCommand::CancelClose));
    assert!(!still_waiting.contains(&egui::ViewportCommand::Close));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !render(false).contains(&egui::ViewportCommand::Close) {
        assert!(
            Instant::now() < deadline,
            "durable close command was never sent"
        );
        std::thread::yield_now();
    }
}

#[test]
fn failed_local_close_keeps_the_edit_available_for_retry() {
    use egui::accesskit::{Action, ActionRequest, TreeId};
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::store::WorkspaceStore;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    #[derive(Clone, Default)]
    struct RecoveringStore {
        attempted: Arc<AtomicBool>,
        saved_title: Arc<Mutex<Option<String>>>,
    }

    impl WorkspaceStore for RecoveringStore {
        fn persist(&self, workspace: &Workspace) -> std::io::Result<()> {
            if !self.attempted.swap(true, Ordering::SeqCst) {
                return Err(std::io::Error::other("injected storage failure"));
            }
            *self.saved_title.lock().unwrap() =
                Some(workspace.page("p-home").unwrap().title.clone());
            Ok(())
        }
    }

    let store = RecoveringStore::default();
    let mut server = WorkspaceServer::with_store(Workspace::seed("Recover"), store.clone());
    server.enable_async_persistence();
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let mut page = client.get_page("p-home").unwrap();
    page.title = "Keep the failed edit".into();
    client.update_page(&page).unwrap();
    let workspace = client.workspace().unwrap();

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |events, close| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(960.0, 640.0),
            )),
            events,
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
    };

    let first_close = render(vec![], true);
    assert!(
        first_close.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    );
    let find_button = |output: egui::FullOutput, name| {
        output
            .platform_output
            .accesskit_update?
            .nodes
            .into_iter()
            .find_map(|(id, node)| (node.label() == Some(name)).then_some(id))
    };
    let click = |target_node| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
    };

    let mut output = first_close;
    let deadline = Instant::now() + Duration::from_secs(3);
    let keep_editing = loop {
        assert!(
            !output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
        );
        if let Some(id) = find_button(output, "Keep editing") {
            break id;
        }
        assert!(
            Instant::now() < deadline,
            "the failed close did not expose recovery"
        );
        output = render(vec![], false);
        std::thread::yield_now();
    };
    render(vec![click(keep_editing)], false);

    let deadline = Instant::now() + Duration::from_secs(3);
    let retry = loop {
        if let Some(id) = find_button(render(vec![], false), "Retry save") {
            break id;
        }
        assert!(
            Instant::now() < deadline,
            "missing Retry save action after storage failure"
        );
        std::thread::yield_now();
    };
    render(vec![click(retry)], false);

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if store.saved_title.lock().unwrap().as_deref() == Some("Keep the failed edit") {
            break;
        }
        render(vec![], false);
        assert!(
            Instant::now() < deadline,
            "retry did not save the same edit"
        );
        std::thread::yield_now();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut output = render(vec![], true);
    while !output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Close)
    {
        assert!(
            Instant::now() < deadline,
            "recovered editor did not allow close"
        );
        output = render(vec![], false);
        std::thread::yield_now();
    }
}

#[test]
fn locked_page_title_resists_direct_text_input() {
    let mut workspace = Workspace::seed("Locked title");
    workspace.settings.landing_page = Some("p-home".into());
    let page = workspace.page_mut("p-home").unwrap();
    page.title = "Locked document".into();
    page.locked = true;

    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let title = preview_page_title(&render(vec![]), "Locked document");
    click_preview(&mut render, title);
    render(vec![egui::Event::Text(" forbidden".into())]);
    preview_page_title(&render(vec![]), "Locked document");
}

#[test]
fn icon_picker_exposes_tabs_and_restores_filter_focus_after_clearing() {
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};
    let mut workspace = Workspace::seed("Picker accessibility");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().icon = "🚀".to_owned();
    let (ctx, mut render) = desktop_preview(workspace, 930.0);
    ctx.enable_accesskit();
    render(vec![]);
    let page = render(vec![]);
    let icon = page
        .shapes
        .iter()
        .filter_map(|shape| text_shape(std::iter::once(&shape.shape), "🚀"))
        .max_by(|a, b| a.galley.size().y.total_cmp(&b.galley.size().y))
        .unwrap();
    click_preview(&mut render, icon.pos + icon.galley.rect.center().to_vec2());

    let filter = preview_text(
        &render(vec![]),
        &ion_of_notes::i18n::ui_text("Filter emoji…"),
    );
    click_preview(&mut render, filter);
    render(vec![egui::Event::Text("cat".into())]);
    let picker = render(vec![]);
    let tree = picker.platform_output.accesskit_update.unwrap();
    let filter_focus = tree.focus;
    let clear = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Button && node.label() == Some("Clear field"))
        .expect("named clear action")
        .0;
    let tab = |label| {
        tree.nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Tab && node.label() == Some(label))
            .expect("named tab")
    };

    assert_eq!(tab("Emoji").1.is_selected(), Some(true));
    assert_eq!(tab("Upload").1.is_selected(), Some(false));
    let upload = tab("Upload").0;

    let action = |action, target_node| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    let result = render(vec![action(Action::Click, clear)]);
    assert_eq!(
        result.platform_output.accesskit_update.unwrap().focus,
        filter_focus
    );
    render(vec![action(Action::Focus, upload)]);
    render(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    let tree = render(vec![]).platform_output.accesskit_update.unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|(id, node)| *id == upload && node.is_selected() == Some(true))
    );
}

#[test]
fn corrupt_local_storage_banner_can_start_a_separate_profile() {
    use ion_of_notes::app::desktop_session::DesktopSession;
    use ion_of_notes::ui::IonOfNotesApp;

    let directory = common::temp_dir("corrupt-local-storage-banner");
    let database = directory.join("ion-of-notes.sqlite3");
    std::fs::write(&database, b"not a SQLite database").unwrap();
    let session = DesktopSession::new_sqlite(
        directory.join("workspace.json"),
        directory.join("collab.json"),
        database.clone(),
    );
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = IonOfNotesApp::with_desktop_session(&creation, None, session);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1320.0, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let temporary = render(vec![]);
    let recovery = preview_text(&temporary, "Start a new local profile");
    let reopened = click_preview(&mut render, recovery);
    assert!(
        text_shape(
            reopened.shapes.iter().map(|shape| &shape.shape),
            "Temporary workspace. Changes are only in memory."
        )
        .is_none()
    );
    assert_eq!(std::fs::read(&database).unwrap(), b"not a SQLite database");
    drop(app);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn temporary_editor_keeps_unsaved_changes_available_when_closing() {
    use ion_of_notes::app::desktop_session::DesktopSession;
    use ion_of_notes::ui::IonOfNotesApp;

    let directory = common::temp_dir("temporary-editor");
    let workspace_path = directory.join("workspace.json");
    std::fs::write(&workspace_path, b"preserve me").unwrap();
    let session = DesktopSession::new(workspace_path.clone(), directory.join("collab.json"));
    let (_, fallback, _) = ion_of_notes::app::fallback_desktop();
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut desktop = IonOfNotesApp::with_desktop_session(&creation, None, session);
    let mut now = 0.0;
    let mut render = |events: Vec<egui::Event>, close: bool| {
        now += 0.5;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1060.0, 700.0),
            )),
            time: Some(now),
            events,
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut desktop, ui, &mut frame));
        output.textures_delta.clear();
        output
    };

    render(vec![], false);
    let initial = render(vec![], false);
    preview_text(&initial, "Temporary workspace. Changes are only in memory.");
    let title = &fallback.pages[0].title;
    let position = preview_page_title(&initial, title);
    for pressed in [true, false] {
        render(
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            false,
        );
    }
    render(
        vec![
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Text(" note".into()),
        ],
        false,
    );
    let changed = render(vec![], false);
    preview_page_title(&changed, &format!("{title} note"));
    assert!(
        text_shape(
            changed.shapes.iter().map(|shape| &shape.shape),
            "Local changes saved."
        )
        .is_none()
    );
    let close = render(vec![], true);
    let commands = &close.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!commands.contains(&egui::ViewportCommand::Close));
    preview_text(&close, "Temporary changes will be lost.");
    preview_text(&close, "Export recovery copy");
    assert_eq!(std::fs::read(&workspace_path).unwrap(), b"preserve me");
    common::remove(&workspace_path);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn stopped_workspace_worker_preserves_the_draft_and_reopens_the_profile() {
    use egui::accesskit::{Action, ActionRequest, TreeId};
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::DesktopSession;
    use ion_of_notes::store::WorkspaceStore;
    use std::time::{Duration, Instant};

    struct FailingLoadStore;

    impl WorkspaceStore for FailingLoadStore {
        fn persist(&self, _: &Workspace) -> std::io::Result<()> {
            Err(std::io::Error::other("injected storage failure"))
        }

        fn load(&self) -> std::io::Result<Option<Workspace>> {
            panic!("injected load failure on the operation worker")
        }
    }

    let folder = common::temp_dir("stopped-worker-recovery");
    let source = folder.join("Recovered import.txt");
    std::fs::write(&source, "Recovered content.").unwrap();
    let session = DesktopSession::new(folder.join("workspace.json"), folder.join("collab.json"));
    let durable = session.open_local();
    assert!(durable.error.is_none());
    let durable_title = durable.workspace.page("p-home").unwrap().title.clone();
    drop(durable);

    let mut visible = Workspace::seed("Visible draft fixture");
    visible.settings.landing_page = Some("p-home".into());
    visible.page_mut("p-home").unwrap().title = "Visible draft".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
        visible.clone(),
        FailingLoadStore,
    ))));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
        &creation, None, client, visible, None, None,
    );
    app.set_desktop_session(session);
    assert!(app.import_workspace_paths(vec![source.clone()]));
    let app = std::rc::Rc::new(std::cell::RefCell::new(app));
    let render_app = std::rc::Rc::clone(&app);
    let render_ctx = ctx.clone();
    let mut render = move |events| {
        let mut output = render_ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 640.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut *render_app.borrow_mut(), ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };

    let deadline = Instant::now() + Duration::from_secs(10);
    let stopped = loop {
        let output = render(vec![]);
        if text_shape(
            output.shapes.iter().map(|shape| &shape.shape),
            "The workspace operation worker stopped.",
        )
        .is_some()
        {
            break output;
        }
        assert!(
            Instant::now() < deadline,
            "the stopped worker view never appeared"
        );
        std::thread::yield_now();
    };
    preview_text(&stopped, "Export recovery copy");
    preview_text(&stopped, "Reopen profile");

    let recovery = folder.join("draft-recovery.json");
    app.borrow_mut().export_recovery_copy_to(&recovery).unwrap();
    let exported: Workspace = serde_json::from_slice(&std::fs::read(&recovery).unwrap()).unwrap();
    assert_eq!(
        exported.page("p-home").unwrap().title,
        "Visible draft",
        "the visible draft was not preserved"
    );

    let output = render(vec![]);
    let reopen = output
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .find(|(_, node)| node.label() == Some("Reopen profile"))
        .expect("named reopen action")
        .0;
    render(vec![egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: reopen,
        data: None,
    })]);
    let deadline = Instant::now() + Duration::from_secs(5);
    let reopened_copy = folder.join("reopened.json");
    loop {
        let output = render(vec![]);
        if text_shape(
            output.shapes.iter().map(|shape| &shape.shape),
            "The workspace operation worker stopped.",
        )
        .is_none()
        {
            app.borrow_mut()
                .export_recovery_copy_to(&reopened_copy)
                .unwrap();
            break;
        }
        assert!(Instant::now() < deadline, "the profile did not reopen");
        std::thread::yield_now();
    }
    let reopened: Workspace =
        serde_json::from_slice(&std::fs::read(&reopened_copy).unwrap()).unwrap();
    assert_eq!(reopened.page("p-home").unwrap().title, durable_title);

    for name in [
        "workspace.json",
        "collab.json",
        "workspaces.json",
        "draft-recovery.json",
        "reopened.json",
        "Recovered import.txt",
    ] {
        common::remove(&folder.join(name));
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn acknowledged_import_rebuilds_the_local_view_from_the_server_when_apply_fails() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::Page;

    let folder = common::temp_dir("import-reconciliation");
    let mut server_workspace = Workspace::seed("Server workspace");
    server_workspace.settings.landing_page = Some("p-home".into());
    server_workspace
        .add_page(Page::new("import-parent", "Imported parent", ""))
        .unwrap();
    let mut child = Page::new("import-child", "Imported child", "");
    child.parent = Some("import-parent".into());
    server_workspace.add_page(child.clone()).unwrap();
    let mut stale = Workspace::seed("Local view");
    stale.settings.landing_page = Some("p-home".into());
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        server_workspace.clone(),
    ))));
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
        &creation, None, client, stale, None, None,
    );
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 640.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);

    app.apply_acknowledged_import(vec![child]);
    let recovery = folder.join("reconciled.json");
    app.export_recovery_copy_to(&recovery).unwrap();
    let workspace: Workspace = serde_json::from_slice(&std::fs::read(&recovery).unwrap()).unwrap();
    let imported = workspace
        .page("import-child")
        .expect("authoritative server snapshot restored");
    assert_eq!(imported.parent.as_deref(), Some("import-parent"));
    assert!(workspace.page("import-parent").is_some());
    common::remove(&recovery);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn importing_workspace_content_keeps_frames_available_until_storage_responds() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let folder = common::temp_dir("desktop-import");
    let source = folder.join("Imported notes.txt");
    std::fs::write(&source, "An imported paragraph.").unwrap();
    let catalog_path = folder.join("workspaces.json");
    let observed_catalog = catalog_path.clone();
    let (store, writing, release) = common::controlled_workspace_store();
    let (painted, frame_painted) = mpsc::channel();
    let (finished, import_finished) = mpsc::channel();
    let (close, close_request) = mpsc::channel();
    let (canceled, close_canceled) = mpsc::channel();

    let desktop = std::thread::spawn(move || {
        let workspace = Workspace::seed("Import fixture");
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
            workspace.clone(),
            store,
        ))));
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
            &creation,
            None,
            client,
            workspace,
            None,
            Some(catalog_path.clone()),
        );
        assert!(app.import_workspace_paths(vec![source]));
        let mut frame = eframe::Frame::_new_kittest();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut reported_progress = false;
        loop {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 660.0),
                )),
                ..Default::default()
            };
            let asked_to_close = close_request.try_recv().is_ok();
            if asked_to_close {
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .events
                    .push(egui::ViewportEvent::Close);
            }
            let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            if asked_to_close {
                canceled
                    .send(
                        commands.contains(&egui::ViewportCommand::CancelClose)
                            && !commands.contains(&egui::ViewportCommand::Close),
                    )
                    .unwrap();
            }
            let closed = commands.contains(&egui::ViewportCommand::Close);
            output.textures_delta.clear();
            if !reported_progress
                && text_shape(
                    output.shapes.iter().map(|shape| &shape.shape),
                    "Saving imported pages…",
                )
                .is_some()
            {
                painted.send(()).unwrap();
                reported_progress = true;
            }
            if closed {
                let bytes =
                    std::fs::read(&catalog_path).expect("the catalog was published before close");
                let catalog: WorkspaceCatalog = serde_json::from_slice(&bytes).unwrap();
                let page = catalog
                    .active()
                    .unwrap()
                    .pages
                    .iter()
                    .find(|page| page.title == "Imported notes")
                    .expect("the imported page was saved");
                assert_eq!(page.blocks[0].text, "An imported paragraph.");
                finished.send(()).unwrap();
                return;
            }
            assert!(Instant::now() < deadline, "the import did not finish");
            std::thread::yield_now();
        }
    });

    writing
        .recv_timeout(Duration::from_secs(5))
        .expect("import reached storage");
    let responsive = frame_painted.recv_timeout(Duration::from_secs(2));
    close.send(()).unwrap();
    let close_waited = close_canceled.recv_timeout(Duration::from_secs(2));
    let premature_publication = observed_catalog.exists();
    release.send(Ok(())).unwrap();
    import_finished
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    desktop.join().unwrap();
    assert!(
        responsive.is_ok(),
        "the desktop frame blocked on the import"
    );
    assert!(
        !premature_publication,
        "the catalog published the import before acknowledgment"
    );
    assert!(
        close_waited.unwrap_or(false),
        "a close request must wait for the import acknowledgment"
    );
    common::remove(&observed_catalog);
    common::remove(&folder.join("Imported notes.txt"));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn delayed_workspace_operation_shows_progress_and_close_waits() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::time::{Duration, Instant};

    let folder = common::temp_dir("delayed-workspace-operation");
    let source = folder.join("Delayed import.txt");
    std::fs::write(&source, "A delayed paragraph.").unwrap();
    let catalog_path = folder.join("workspaces.json");
    let (store, writing, release) = common::controlled_workspace_store();
    let workspace = Workspace::seed("Delayed operation fixture");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
        workspace.clone(),
        store,
    ))));
    let ctx = egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
        &creation,
        None,
        client,
        workspace,
        None,
        Some(catalog_path.clone()),
    );
    assert!(app.import_workspace_paths(vec![source.clone()]));
    let clock = std::cell::Cell::new(0.0);
    let close_requested = std::cell::Cell::new(false);
    let mut render = |events| {
        clock.set(clock.get() + 1.0);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1080.0, 760.0),
            )),
            events,
            time: Some(clock.get()),
            ..Default::default()
        };
        if close_requested.replace(false) {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
    };

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        render(vec![]);
        if writing.try_recv().is_ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the workspace operation did not reach storage"
        );
        std::thread::yield_now();
    }
    let mut delayed = render(vec![]);
    for _ in 0..34 {
        delayed = render(vec![]);
    }
    preview_text(&delayed, "This operation is taking longer than expected.");
    preview_text(&delayed, "Saving imported pages…");
    preview_text(&delayed, "Export recovery copy");
    preview_text(&delayed, "Keep waiting");
    close_requested.set(true);
    let close = render(vec![]);
    let commands = &close.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!commands.contains(&egui::ViewportCommand::Close));

    release.send(Ok(())).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut output = render(vec![]);
    while !output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Close)
    {
        output = render(vec![]);
        assert!(
            Instant::now() < deadline,
            "the delayed operation did not finish close"
        );
        std::thread::yield_now();
    }
    let catalog: WorkspaceCatalog =
        serde_json::from_slice(&std::fs::read(&catalog_path).unwrap()).unwrap();
    assert!(
        catalog
            .active()
            .unwrap()
            .pages
            .iter()
            .any(|page| page.title == "Delayed import")
    );
    common::remove(&catalog_path);
    common::remove(&source);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn catalog_switch_keeps_frames_available_and_installs_the_acknowledged_workspace() {
    held_catalog_switch(CatalogSwitchCase::Success);
}

#[test]
fn rejected_catalog_switch_returns_to_the_departing_workspace() {
    held_catalog_switch(CatalogSwitchCase::TargetRejected);
}

#[test]
fn failed_catalog_rollback_keeps_the_source_available_for_recovery() {
    held_catalog_switch(CatalogSwitchCase::RollbackRejected);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogSwitchCase {
    Success,
    TargetRejected,
    RollbackRejected,
}

fn held_catalog_switch(case: CatalogSwitchCase) {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::WorkspaceCatalog;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const SOURCE: &str = "departing-workspace";
    const TARGET: &str = "incoming-workspace";
    const ERROR: &str = "test rejected the target workspace";
    let rollback_rejected = case == CatalogSwitchCase::RollbackRejected;
    let target_rejected = case == CatalogSwitchCase::TargetRejected;
    let folder = common::temp_dir("desktop-catalog-switch");
    let catalog_path = folder.join("workspaces.json");
    let observed_catalog = catalog_path.clone();
    let (store, writing, release) = common::controlled_workspace_store();
    let (painted, frame_painted) = mpsc::channel();
    let (finished, transition_finished) = mpsc::channel();

    let desktop = std::thread::spawn(move || {
        let mut source = Workspace::seed("Departing workspace");
        source.settings.id = SOURCE.into();
        source.settings.landing_page = Some("p-home".into());
        source.page_mut("p-home").unwrap().title = "Departing document".into();
        let mut target = Workspace::seed("Incoming workspace");
        target.settings.id = TARGET.into();
        target.settings.landing_page = Some("p-home".into());
        target.page_mut("p-home").unwrap().title = "Incoming document".into();
        let mut catalog = WorkspaceCatalog::new(source.clone());
        catalog.add(target);
        assert!(catalog.switch(SOURCE));
        ion_of_notes::store::save_catalog(&catalog_path, &catalog).unwrap();

        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
            source.clone(),
            store,
        ))));
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = ion_of_notes::ui::IonOfNotesApp::with_client_catalog(
            &creation,
            None,
            client,
            source,
            Some(catalog),
            Some(catalog_path),
        );
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |app: &mut ion_of_notes::ui::IonOfNotesApp, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1080.0, 780.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        let mut initial_frame = |events| render(&mut app, events);
        let initial = wait_for_document_title(&mut initial_frame, "Departing document");
        click_preview(
            &mut initial_frame,
            preview_page_title(&initial, "Departing document"),
        );
        let edited = initial_frame(vec![
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Text(" edited".into()),
        ]);
        preview_page_title(&edited, "Departing document edited");

        assert!(app.activate_local_workspace(TARGET));
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut reported_progress = false;
        loop {
            let output = render(&mut app, vec![]);
            let shows =
                |label| text_shape(output.shapes.iter().map(|shape| &shape.shape), label).is_some();
            if !reported_progress && shows("Changing workspace…") {
                painted.send(()).unwrap();
                reported_progress = true;
            }
            let showed_error = output.shapes.iter().any(|shape| match &shape.shape {
                egui::Shape::Text(text) => text.galley.text().contains(ERROR),
                _ => false,
            });
            let recovery = shows("Temporary workspace. Changes are only in memory.");
            if rollback_rejected && (showed_error || recovery) {
                assert!(
                    recovery,
                    "the source is still using a mismatched storage session"
                );
                assert!(shows("Departing document edited"));
                finished.send(()).unwrap();
                return;
            }
            if target_rejected && showed_error {
                assert!(shows("Departing document edited"));
                assert!(!shows("Incoming document"));
                finished.send(()).unwrap();
                return;
            }
            if case == CatalogSwitchCase::Success && shows("Incoming document") {
                finished.send(()).unwrap();
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the workspace switch did not finish"
            );
            std::thread::yield_now();
        }
    });

    let departing = writing
        .recv_timeout(Duration::from_secs(5))
        .expect("source edit reached storage");
    assert_eq!(departing.settings.id, SOURCE);
    assert_eq!(
        departing.page("p-home").unwrap().title,
        "Departing document edited"
    );
    release.send(Ok(())).unwrap();
    let proposed = writing
        .recv_timeout(Duration::from_secs(5))
        .expect("target reached storage");
    assert_eq!(proposed.settings.id, TARGET);
    let responsive = frame_painted.recv_timeout(Duration::from_secs(2));
    let read_catalog = || -> WorkspaceCatalog {
        serde_json::from_slice(&std::fs::read(&observed_catalog).unwrap()).unwrap()
    };
    let checkpoint = read_catalog();
    let while_held = checkpoint.active_id.clone();
    assert_eq!(
        checkpoint.active().unwrap().page("p-home").unwrap().title,
        "Departing document edited"
    );
    let blocked_temp_file = observed_catalog.with_extension("tmp");
    if rollback_rejected {
        std::fs::create_dir(&blocked_temp_file).unwrap();
    }
    release
        .send(if target_rejected {
            Err(std::io::Error::other(ERROR))
        } else {
            Ok(())
        })
        .unwrap();
    if rollback_rejected {
        let rollback = writing
            .recv_timeout(Duration::from_secs(5))
            .expect("rollback reached storage");
        assert_eq!(rollback.settings.id, SOURCE);
        release.send(Err(std::io::Error::other(ERROR))).unwrap();
    }
    transition_finished
        .recv_timeout(Duration::from_secs(6))
        .unwrap();
    desktop.join().unwrap();
    assert!(
        responsive.is_ok(),
        "the desktop frame blocked while switching"
    );
    assert_eq!(
        while_held, SOURCE,
        "the target was selected while storage was blocked"
    );
    if rollback_rejected {
        std::fs::remove_dir_all(&blocked_temp_file).unwrap();
    }
    assert_eq!(
        read_catalog().active_id,
        if case == CatalogSwitchCase::Success {
            TARGET
        } else {
            SOURCE
        }
    );
    common::remove(&observed_catalog);
    let _ = std::fs::remove_dir_all(&folder);
}
#[test]
fn fresh_local_video_playback_does_not_panic_on_session_identity() {
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};
    use ion_of_notes::model::{FileUpload, UploadStatus};

    let mut workspace = Workspace::seed("Fresh playback fixture");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.file_uploads.push(FileUpload {
        object: "file_upload".into(),
        id: "media-video-missing-probe".into(),
        created_time: "2026-12-20T00:00:00Z".into(),
        last_edited_time: "2026-12-20T00:00:00Z".into(),
        expiry_time: None,
        status: UploadStatus::Uploaded,
        completed: true,
        filename: Some("probe.mp4".into()),
        content_type: Some("video/mp4".into()),
        content_length: Some(16),
        upload_url: None,
        complete_url: None,
        created_by: Some("m-owner".into()),
        page_id: Some("p-home".into()),
    });
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(ion_of_notes::app::DesktopApi::Local(Box::new(
        WorkspaceServer::new(workspace.clone()),
    )));
    let mut app = ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
    let mut render = |events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 780.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let initial = render(vec![]);
    let more = initial
        .platform_output
        .accesskit_update
        .expect("access tree")
        .nodes
        .into_iter()
        .find(|(_, node)| {
            node.role() == Role::Button
                && node.label() == Some(ion_of_notes::i18n::t("more").as_str())
        })
        .expect("page actions trigger")
        .0;
    render(vec![egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: more,
        data: None,
    })]);
    render(vec![]);
    let menu = render(vec![]);
    let videos = preview_text(&menu, &ion_of_notes::i18n::t("videos"));
    click_preview(&mut render, videos);
    let viewer = render(vec![]);
    let play = preview_text(&viewer, &ion_of_notes::i18n::t("play_video"));
    click_preview(&mut render, play);
    let expected = ion_of_notes::i18n::t_arg(
        "video_retry_playback",
        "detail",
        "not found: media-video-missing-probe",
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    loop {
        let output = render(vec![]);
        if text_shape(output.shapes.iter().map(|shape| &shape.shape), &expected).is_some() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "playback failure status was not shown; session identity/play path did not complete cleanly"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn video_viewer_uses_borrowed_rows_and_shared_surfaces() {
    let viewer = include_str!("../src/ui/video_viewer.rs");
    let templates = include_str!("../src/ui/dialogs/templates.rs");
    for source in [viewer, templates] {
        assert!(source.contains("centered_dialog("));
        assert!(source.contains("callout_card("));
    }
    assert!(!viewer.contains("Vec<FileUpload>"));
    assert!(!viewer.contains(".cloned()"));
    assert!(viewer.contains("filename.as_deref()"));
}

#[test]
fn e2ee_settings_page_enables_locks_and_unlocks_empty_workspace() {
    use ion_of_notes::credential_store::MemoryCredentialStore;

    for id in ["e2ee_status", "e2ee_lock", "e2ee_recovery", "e2ee_devices"] {
        assert!(
            rows_for("Encryption").iter().any(|row| row.id == id),
            "Encryption settings row {id} is missing"
        );
    }
    let mut workspace = Workspace::default();
    workspace.name = "Encrypted notes".into();
    workspace.settings.id = "e2ee-ui-enable".into();
    let (_, mut render, app) = desktop_preview_with_catalog(workspace, 930.0, None);
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::new(MemoryCredentialStore::default()));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let screen = render(vec![]);
    preview_text(&screen, "Enable E2EE");
    let enable = click_preview(&mut render, preview_text(&screen, "Enable E2EE"));
    preview_text(&enable, "End-to-end encrypted");
    preview_text(&enable, "I saved it");
    let key = enable
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.text().len() >= 44
                    && text.galley.text().chars().all(|ch| {
                        ch.is_ascii_alphanumeric() || ch == '+' || ch == '/' || ch == '='
                    })
                    && text.pos.x > 300.0 =>
            {
                Some(text.galley.text().to_string())
            }
            _ => None,
        })
        .expect("recovery key is displayed after enabling E2EE");
    let dismissed = click_preview(&mut render, preview_text(&enable, "I saved it"));
    preview_text(&dismissed, "Recovery key hidden.");
    let locked = click_preview(&mut render, preview_text(&dismissed, "Lock workspace"));
    preview_text(&locked, "Workspace locked.");
    let trusted = click_preview(&mut render, preview_text(&locked, "Unlock on this device"));
    preview_text(&trusted, "Workspace unlocked on this trusted device.");
    preview_text(&trusted, "Lock workspace");

    let locked_again = click_preview(&mut render, preview_text(&trusted, "Lock workspace"));
    preview_text(&locked_again, "Workspace locked.");
    let recovery_form = click_preview(
        &mut render,
        preview_text(&locked_again, "Use recovery key instead"),
    );
    let hint = preview_text(&recovery_form, "Recovery key");
    click_preview(&mut render, hint);
    render(vec![egui::Event::Text(key)]);
    let ready = render(vec![]);
    let unlocked = click_preview(&mut render, preview_text(&ready, "Unlock workspace"));
    preview_text(&unlocked, "Workspace unlocked on this device.");
    preview_text(&unlocked, "Lock workspace");
    assert!(app.borrow().workspace_is_encrypted());
}

#[test]
fn workspace_dialog_creates_an_end_to_end_encrypted_workspace() {
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use std::time::{Duration, Instant};

    let mut workspace = Workspace::seed("Plain workspace");
    workspace.settings.landing_page = Some("p-home".into());
    let (_, mut render, app) = desktop_preview_with_catalog(workspace, 930.0, None);
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::new(MemoryCredentialStore::default()));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let settings = render(vec![]);
    preview_text(&settings, "Create encrypted workspace");
    let _ = click_preview(
        &mut render,
        preview_text(&settings, "Create encrypted workspace"),
    );
    let dialog = render(vec![]);
    preview_text(&dialog, "End-to-end encrypted workspace");
    preview_text(&dialog, "Create");
    let name_hint = preview_text(&dialog, "Workspace name");
    click_preview(&mut render, name_hint);
    render(vec![egui::Event::Text("Encrypted space".into())]);
    let ready = render(vec![]);
    click_preview(&mut render, preview_text(&ready, "Create"));

    let deadline = Instant::now() + Duration::from_secs(10);
    let created = loop {
        let output = render(vec![]);
        if output.shapes.iter().any(|shape| {
            text_shape(
                std::iter::once(&shape.shape),
                "End-to-end encrypted workspace created. Save the recovery key.",
            )
            .is_some()
        }) {
            break output;
        }
        assert!(
            Instant::now() < deadline,
            "E2EE workspace creation did not finish"
        );
        std::thread::yield_now();
    };
    preview_text(&created, "End-to-end encrypted");
    preview_text(&created, "I saved it");
    assert!(
        created.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                text.galley.text().len() >= 44
                    && text
                        .galley
                        .text()
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '+' || ch == '/' || ch == '=')
            }
            _ => false,
        }),
        "created encrypted workspace should show a recovery key"
    );
}

#[test]
fn share_dialog_shows_e2ee_status_and_links_to_encryption_settings() {
    let mut workspace = Workspace::seed("Encrypted sharing");
    workspace.settings.id = "e2ee-share-ui".into();
    workspace.settings.content_mode = ion_of_notes::model::WorkspaceContentMode::E2ee;
    workspace.settings.landing_page = Some("p-home".into());
    let (_, mut render) = desktop_preview(workspace, 930.0);
    render(vec![]);
    let frame = render(vec![]);
    let share = preview_text(&frame, &ion_of_notes::i18n::t("share"));
    let _ = click_preview(&mut render, share);
    let share_dialog = render(vec![]);
    preview_text(&share_dialog, "End-to-end encryption");
    preview_text(&share_dialog, "Locked on this device");
    preview_text(&share_dialog, "Manage encryption");
    preview_text(&share_dialog, "Trusted devices: 0");
    preview_text(&share_dialog, "Encrypted page sharing is unavailable.");
    let _ = click_preview(
        &mut render,
        preview_text(&share_dialog, "Manage encryption"),
    );
    let settings = render(vec![]);
    preview_text(&settings, "Recovery key");
    preview_text(&settings, "Workspace lock");
}

#[test]
fn trusted_device_unlocks_after_lock_and_restart_without_recovery_key() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, lock_e2ee_workspace};

    let mut workspace = Workspace::default();
    workspace.name = "Restartable E2EE UI".into();
    workspace.settings.id = "e2ee-ui-restart".into();
    let store: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup =
        initialize_e2ee_workspace(&mut client, "e2ee-ui-restart", "m-owner", store.as_ref())
            .expect("initialize E2EE workspace");
    assert!(!setup.recovery_key.is_empty());
    lock_e2ee_workspace(store.as_ref(), "e2ee-ui-restart").unwrap();
    let (saved_workspace, saved_collab) = {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    drop(client);

    let mut server = WorkspaceServer::new(saved_workspace.clone());
    server.collab = saved_collab.clone();
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) = desktop_test_frame(
        saved_workspace.clone(),
        egui::vec2(1320.0, 930.0),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&store));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let frame = render(vec![]);
    preview_text(&frame, "Unlock on this device");
    preview_text(&frame, "Use recovery key instead");
    let unlocked = click_preview(&mut render, preview_text(&frame, "Unlock on this device"));
    preview_text(&unlocked, "Workspace unlocked on this trusted device.");
    preview_text(&unlocked, "Lock workspace");
    assert!(app.borrow().workspace_is_encrypted());
    drop(render);
    drop(app);

    let mut server = WorkspaceServer::new(saved_workspace.clone());
    server.collab = saved_collab;
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) = desktop_test_frame(
        saved_workspace,
        egui::vec2(1320.0, 930.0),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&store));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let restarted = render(vec![]);
    preview_text(&restarted, "Lock workspace");
    preview_text(&restarted, "End-to-end encrypted");
}

fn scroll_settings_to_bottom(
    render: &mut (impl FnMut(Vec<egui::Event>) -> egui::FullOutput + ?Sized),
) -> egui::FullOutput {
    render(vec![
        egui::Event::PointerMoved(egui::pos2(900.0, 500.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    for _ in 0..12 {
        render(vec![]);
    }
    render(vec![])
}

struct E2eeUiFixture {
    workspace: Workspace,
    collab: ion_of_notes::collab::CollabState,
    first_store: Arc<dyn ion_of_notes::credential_store::CredentialStore>,
    second_store: Arc<dyn ion_of_notes::credential_store::CredentialStore>,
    setup: ion_of_notes::e2ee::E2eeWorkspaceSetup,
}

fn e2ee_ui_fixture(workspace_id: &str) -> E2eeUiFixture {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, store_active_device_id,
        store_device_identity,
    };
    use ion_of_notes::model::DeviceIdentity;

    let mut workspace = Workspace::default();
    workspace.name = "Verified E2EE".into();
    workspace.settings.id = workspace_id.into();
    workspace.settings.onboarding_completed = true;
    let first_store: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let second_store: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup =
        initialize_e2ee_workspace(&mut client, workspace_id, "m-owner", first_store.as_ref())
            .expect("initialize E2EE workspace");
    let first_identity = load_active_device_identity(first_store.as_ref(), workspace_id, "m-owner")
        .unwrap()
        .expect("first device identity");
    let second_identity =
        DeviceIdentity::generate(workspace_id, "m-owner", "device-two", "Phone").unwrap();
    let enrollment = second_identity.enrollment(Some(&first_identity)).unwrap();
    client
        .enroll_e2ee_device_v2(&enrollment)
        .expect("enroll second device");
    store_device_identity(second_store.as_ref(), &second_identity).unwrap();
    store_active_device_id(second_store.as_ref(), workspace_id, "m-owner", "device-two").unwrap();
    let (workspace, collab) = {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    E2eeUiFixture {
        workspace,
        collab,
        first_store,
        second_store,
        setup,
    }
}

fn formatted_verification_code(output: &egui::FullOutput) -> String {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                let value = text.galley.text();
                let bytes = value.as_bytes();
                (bytes.len() == 7
                    && bytes[3] == b' '
                    && bytes[..3].iter().all(u8::is_ascii_digit)
                    && bytes[4..].iter().all(u8::is_ascii_digit))
                .then(|| value.to_string())
            }
            _ => None,
        })
        .expect("formatted six-digit verification code")
}

#[test]
fn e2ee_conflict_draft_survives_restart_encrypted_and_clears_on_resolution() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{
        conflict_draft_credential_key, initialize_e2ee_workspace, store_conflict_draft,
    };
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, derive_page_key, encrypt_page_content,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct CountingStore {
        inner: MemoryCredentialStore,
        reads: AtomicUsize,
    }
    impl CredentialStore for CountingStore {
        fn set(&self, key: &str, secret: &str) -> std::io::Result<()> {
            self.inner.set(key, secret)
        }
        fn get(&self, key: &str) -> std::io::Result<Option<String>> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.inner.get(key)
        }
        fn delete(&self, key: &str) -> std::io::Result<()> {
            self.inner.delete(key)
        }
        fn set_private_blob(&self, key: &str, blob: &str) -> std::io::Result<()> {
            self.inner.set_private_blob(key, blob)
        }
        fn get_private_blob(&self, key: &str) -> std::io::Result<Option<String>> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.inner.get_private_blob(key)
        }
        fn delete_private_blob(&self, key: &str) -> std::io::Result<()> {
            self.inner.delete_private_blob(key)
        }
    }

    const WORKSPACE: &str = "e2ee-conflict-draft-restart";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.name = "Conflict draft workspace".into();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let counting = Arc::new(CountingStore::default());
    let store: Arc<dyn CredentialStore> = counting.clone();
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup =
        initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", counting.as_ref()).unwrap();
    let key = setup.content_key.clone();
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    let base_page = Page::new(PAGE, "Base title", "");
    client
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&base_page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let (workspace, collab) = {
        let DesktopApi::Local(server) = client.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    let mut server = WorkspaceServer::new(workspace.clone());
    server.collab = collab.clone();
    let mut other = Client::new(DesktopApi::Local(Box::new(server)));
    let remote_page = Page::new(PAGE, "Remote title", "");
    other
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&remote_page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(1),
            },
        )
        .unwrap();
    let (workspace, collab) = {
        let DesktopApi::Local(server) = other.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    let draft_page = Page::new(PAGE, "Remote title local", "");
    store_conflict_draft(store.as_ref(), &key, WORKSPACE, "m-owner", &draft_page, 2)
        .expect("persisted encrypted conflict draft");
    let draft_key = conflict_draft_credential_key(WORKSPACE, "m-owner", PAGE);
    let stored = store
        .get_private_blob(&draft_key)
        .unwrap()
        .expect("conflict draft persisted privately");
    assert!(
        !stored.contains("Remote title local"),
        "persisted draft must be ciphertext only"
    );

    let mut server = WorkspaceServer::new(workspace.clone());
    server.collab = collab.clone();
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) = desktop_test_frame(
        workspace.clone(),
        egui::vec2(1320.0, 930.0),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&store));
    let deadline = Instant::now() + Duration::from_secs(10);
    render(vec![]);
    let mut screen;
    loop {
        screen = render(vec![]);
        if preview_has_text(&screen, "Resolve encrypted page conflict")
            && preview_has_text(&screen, "Save draft as new page")
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "persisted conflict draft was not restored after restart: {:?}",
            frame_debug_texts(&screen)
        );
        std::thread::yield_now();
    }
    click_preview(&mut render, preview_text(&screen, "Compare versions"));
    let compared = render(vec![]);
    assert!(preview_has_text(&compared, "Remote title local"));
    click_preview(
        &mut render,
        preview_text(&compared, "Reload remote version"),
    );
    let confirming = render(vec![]);
    click_preview(
        &mut render,
        preview_text(&confirming, "Confirm reload remote version"),
    );
    loop {
        screen = render(vec![]);
        if !preview_has_text(&screen, "Resolve encrypted page conflict") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "resolved draft conflict did not clear: {:?}",
            frame_debug_texts(&screen)
        );
        std::thread::yield_now();
    }
    for _ in 0..3 {
        let _ = render(vec![]);
    }
    assert!(
        store.get_private_blob(&draft_key).unwrap().is_none(),
        "resolved conflict draft must be removed from private storage"
    );
    counting.reads.store(0, Ordering::SeqCst);
    for _ in 0..10 {
        let _ = render(vec![]);
    }
    assert_eq!(
        counting.reads.load(Ordering::SeqCst),
        0,
        "stable E2EE frames must not query private draft storage"
    );
}

fn frame_debug_texts(output: &egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn e2ee_trusted_device_shows_verify_action_and_starts_code_challenge() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;

    let fixture = e2ee_ui_fixture("e2ee-ui-verify-start");
    let mut server = WorkspaceServer::new(fixture.workspace.clone());
    server.collab = fixture.collab.clone();
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) = desktop_test_frame(
        fixture.workspace.clone(),
        egui::vec2(1320.0, 1500.0),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&fixture.first_store));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let frame = scroll_settings_to_bottom(&mut render);
    preview_text(&frame, "Phone · device-two · Needs verification");
    preview_text(&frame, "Verify device");
    let started = click_preview(&mut render, preview_text(&frame, "Verify device"));
    preview_text(
        &started,
        "Verification started. Compare the code on both devices.",
    );
    let code = formatted_verification_code(&started);
    assert_eq!(code.len(), 7);
    preview_text(&started, "Waiting for the other device to confirm.");
}

#[test]
fn e2ee_pending_target_device_confirms_challenge_code() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::e2ee::{start_device_verification, store_workspace_key};

    let fixture = e2ee_ui_fixture("e2ee-ui-verify-target");
    store_workspace_key(
        fixture.second_store.as_ref(),
        "e2ee-ui-verify-target",
        &fixture.setup.content_key,
    )
    .unwrap();
    let mut server = WorkspaceServer::new(fixture.workspace.clone());
    server.collab = fixture.collab.clone();
    let mut setup_client = Client::new(DesktopApi::Local(Box::new(server)));
    let (challenge, code) = start_device_verification(
        &mut setup_client,
        "e2ee-ui-verify-target",
        "m-owner",
        "device-two",
        fixture.first_store.as_ref(),
    )
    .expect("start verification");
    let pending_for_target = setup_client
        .list_e2ee_verifications_v2()
        .expect("list pending verifications");
    assert_eq!(pending_for_target.len(), 1);
    let (workspace, collab) = {
        let DesktopApi::Local(server) = setup_client.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    assert_eq!(collab.e2ee_verifications.len(), 1);
    drop(setup_client);

    let mut server = WorkspaceServer::new(workspace.clone());
    server.collab = collab;
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 1500.0), None, client, true);
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&fixture.second_store));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let frame = scroll_settings_to_bottom(&mut render);
    let formatted = format!("{} {}", &code[..3], &code[3..]);
    preview_text(&frame, &formatted);
    preview_text(&frame, "They match");
    preview_text(
        &frame,
        "Phone · device-two · This device · Needs verification",
    );
    let acknowledged = click_preview(&mut render, preview_text(&frame, "They match"));
    preview_text(
        &acknowledged,
        "Verification code confirmed. Waiting for the other device.",
    );
    assert!(
        text_shape(
            acknowledged.shapes.iter().map(|shape| &shape.shape),
            "They match"
        )
        .is_none(),
        "target confirm button disappears after acknowledgement"
    );
    preview_text(
        &acknowledged,
        "Phone · device-two · This device · Needs verification",
    );
    assert_eq!(challenge.target_device_id, "device-two");
}

#[test]
fn e2ee_trusted_device_confirms_matched_code_and_marks_device_trusted() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::e2ee::{
        ack_e2ee_verification, load_verification_code, start_device_verification,
    };

    let fixture = e2ee_ui_fixture("e2ee-ui-verify-confirm");
    let mut server = WorkspaceServer::new(fixture.workspace.clone());
    server.collab = fixture.collab.clone();
    let mut setup_client = Client::new(DesktopApi::Local(Box::new(server)));
    let (previous, _) = start_device_verification(
        &mut setup_client,
        "e2ee-ui-verify-confirm",
        "m-owner",
        "device-two",
        fixture.first_store.as_ref(),
    )
    .expect("start verification");
    let (challenge, code) = start_device_verification(
        &mut setup_client,
        "e2ee-ui-verify-confirm",
        "m-owner",
        "device-two",
        fixture.first_store.as_ref(),
    )
    .expect("start verification");
    assert!(
        load_verification_code(
            fixture.first_store.as_ref(),
            "e2ee-ui-verify-confirm",
            "m-owner",
            &previous.challenge_id
        )
        .unwrap()
        .is_none()
    );
    ack_e2ee_verification(
        &mut setup_client,
        "e2ee-ui-verify-confirm",
        "m-owner",
        &challenge.challenge_id,
        fixture.second_store.as_ref(),
    )
    .expect("target acknowledges code");
    let (workspace, collab) = {
        let DesktopApi::Local(server) = setup_client.api_mut() else {
            panic!("local desktop client");
        };
        (server.workspace.clone(), server.collab.clone())
    };
    drop(setup_client);

    let mut server = WorkspaceServer::new(workspace.clone());
    server.collab = collab;
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 1500.0), None, client, true);
    app.borrow_mut()
        .set_e2ee_credential_store(Arc::clone(&fixture.first_store));
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let frame = scroll_settings_to_bottom(&mut render);
    let formatted = format!("{} {}", &code[..3], &code[3..]);
    preview_text(&frame, &formatted);
    preview_text(&frame, "They match");
    preview_text(&frame, "Phone · device-two · Needs verification");
    let confirmed = click_preview(&mut render, preview_text(&frame, "They match"));
    preview_text(&confirmed, "Device verified and trusted.");
    preview_text(&confirmed, "Phone · device-two · Trusted");
    assert!(
        load_verification_code(
            fixture.first_store.as_ref(),
            "e2ee-ui-verify-confirm",
            "m-owner",
            &challenge.challenge_id,
        )
        .unwrap()
        .is_none(),
        "completed verification code is forgotten locally"
    );
}

#[test]
fn revoked_recovery_view() {
    use ion_of_notes::{
        app::DesktopApi,
        client::Client,
        e2ee::{load_active_device_id, load_workspace_key},
    };
    let mut f = e2ee_ui_fixture("test-revoked");
    f.collab.e2ee_devices[0].revoked_at = Some("2026-12-29T00:00:00Z".into());
    let mut server = WorkspaceServer::new(f.workspace.clone());
    server.collab = f.collab;
    let (_, mut render, app) = desktop_test_frame(
        f.workspace,
        egui::vec2(1320.0, 930.0),
        None,
        Client::new(DesktopApi::Local(Box::new(server))),
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(f.first_store.clone());
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let form = render(vec![]);
    click_preview(&mut render, preview_text(&form, "Recovery key"));
    render(vec![egui::Event::Text(f.setup.recovery_key)]);
    let ready = render(vec![]);
    let unlocked = click_preview(&mut render, preview_text(&ready, "Unlock workspace"));
    preview_text(&unlocked, "Lock workspace");
    assert_eq!(
        load_workspace_key(f.first_store.as_ref(), "test-revoked").unwrap(),
        Some(f.setup.content_key)
    );
    assert_eq!(
        load_active_device_id(f.first_store.as_ref(), "test-revoked", "m-owner").unwrap(),
        None
    );
}

#[test]
fn e2ee_sharing_counts_only_verified_devices() {
    use ion_of_notes::{app::DesktopApi, client::Client};
    let f = e2ee_ui_fixture("verified-count");
    let mut w = Workspace::seed("Encrypted sharing");
    w.settings = f.workspace.settings;
    w.settings.landing_page = Some("p-home".into());
    let mut server = WorkspaceServer::new(w.clone());
    server.collab = f.collab;
    let (_, mut render, app) = desktop_test_frame(
        w,
        egui::vec2(1320.0, 930.0),
        None,
        Client::new(DesktopApi::Local(Box::new(server))),
        true,
    );
    app.borrow_mut().set_e2ee_credential_store(f.first_store);
    render(vec![]);
    let frame = render(vec![]);
    click_preview(
        &mut render,
        preview_text(&frame, &ion_of_notes::i18n::t("share")),
    );
    preview_text(&render(vec![]), "Trusted devices: 1");
}

#[test]
fn encrypted_desktop_editor_saves_text_to_sqlite_and_hides_it_when_locked() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::model::{decrypt_page_content, derive_page_key};
    use ion_of_notes::store::{SqliteStore, WorkspaceStore};

    let directory = common::temp_dir("e2ee-desktop-editor");
    let database = directory.join("workspace.sqlite3");
    let store = SqliteStore::open(&database).unwrap();
    let mut workspace = Workspace::default();
    workspace.settings.id = "e2ee-desktop-editor".into();
    workspace.settings.onboarding_completed = true;
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_stores(
        workspace,
        Default::default(),
        store.clone(),
        store.clone(),
    ))));
    let setup = initialize_e2ee_workspace(
        &mut client,
        "e2ee-desktop-editor",
        "m-owner",
        credentials.as_ref(),
    )
    .unwrap();
    let workspace = client.workspace().unwrap();
    let (_, mut render, app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 930.0), None, client, true);
    app.borrow_mut().set_e2ee_credential_store(credentials);
    render(vec![]);
    let screen = render(vec![]);
    let draft = click_preview(&mut render, preview_text(&screen, "New encrypted page"));
    click_preview(&mut render, preview_text(&draft, "Encrypted page title"));
    render(vec![egui::Event::Text("Private graphical title".into())]);
    let screen = render(vec![]);
    click_preview(&mut render, preview_text(&screen, "Encrypted block text"));
    render(vec![egui::Event::Text("Private graphical body".into())]);
    let screen = render(vec![]);
    click_preview(&mut render, preview_text(&screen, "Save encrypted page"));

    let reopened = SqliteStore::open(&database).unwrap();
    assert!(reopened.load().unwrap().unwrap().pages.is_empty());
    let collab = reopened.load_collab().unwrap().unwrap();
    assert_eq!(collab.e2ee_pages.len(), 1);
    let page = collab.e2ee_pages.values().next().unwrap();
    let key = derive_page_key(&setup.content_key, "e2ee-desktop-editor", &page.page_id).unwrap();
    let decrypted =
        decrypt_page_content(&page.blob, &key, "e2ee-desktop-editor", &page.page_id).unwrap();
    assert_eq!(decrypted.title, "Private graphical title");
    assert_eq!(decrypted.blocks[0].text, "Private graphical body");
    for entry in std::fs::read_dir(&directory).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        for secret in ["Private graphical title", "Private graphical body"] {
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes())
            );
        }
    }

    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let screen = render(vec![]);
    let locked = click_preview(&mut render, preview_text(&screen, "Lock workspace"));
    preview_text(&locked, "Workspace locked.");
    for secret in ["Private graphical title", "Private graphical body"] {
        assert!(
            locked
                .shapes
                .iter()
                .all(|shape| text_shape(std::iter::once(&shape.shape), secret).is_none())
        );
    }
    drop(render);
    drop(app);
    drop(reopened);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn encrypted_page_access_adds_a_verified_device_from_the_desktop() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::e2ee::sharing::SharingSession;
    use ion_of_notes::model::{EncryptedE2eePageInput, derive_page_key, encrypt_page_content};

    let mut fixture = e2ee_ui_fixture("encrypted-access-ui");
    fixture.collab.members[0].name = "Known owner account".into();
    fixture.collab.e2ee_devices[1].trusted_at = Some(ion_of_notes::model::now_iso());
    let mut server = WorkspaceServer::new(fixture.workspace.clone());
    server.collab = fixture.collab;
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    SharingSession::new(
        &mut client,
        fixture.second_store.as_ref(),
        "encrypted-access-ui",
        "m-owner",
    )
    .enable()
    .unwrap();
    let mut page = Workspace::seed("MLS access")
        .page("p-home")
        .unwrap()
        .clone();
    page.title = "Owner's encrypted page".into();
    let key = derive_page_key(&fixture.setup.content_key, "encrypted-access-ui", &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, "encrypted-access-ui").unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let (_, mut render, app) = desktop_test_frame(
        fixture.workspace,
        egui::vec2(1320., 930.),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(fixture.first_store);
    render(vec![]);
    let screen = render(vec![]);
    let opened = click_preview(&mut render, preview_text(&screen, "Share"));
    preview_text(&opened, "Encrypted page access");
    let menu = click_preview(
        &mut render,
        preview_text(&opened, "Choose a workspace member"),
    );
    let selected = click_preview(&mut render, preview_text(&menu, "Known owner account"));
    let menu = click_preview(&mut render, preview_text(&selected, "Can view"));
    let access = click_preview(&mut render, preview_text(&menu, "Full access"));
    let result = click_preview(&mut render, preview_text(&access, "Apply encrypted access"));
    preview_text(&result, "Encrypted page access");
    preview_text(&result, "Known owner account");
    preview_text(&result, "Full access");
    let full_access_count = result
        .shapes
        .iter()
        .filter(|shape| text_shape(std::iter::once(&shape.shape), "Full access").is_some())
        .count();
    assert_eq!(
        full_access_count, 2,
        "permission appears in the persisted grant list and picker"
    );
}

#[test]
fn e2ee_settings_requires_confirmation_before_revoking_a_device() {
    use ion_of_notes::app::DesktopApi;

    let fixture = e2ee_ui_fixture("settings-device-revocation");
    let mut server = WorkspaceServer::new(fixture.workspace.clone());
    server.collab = fixture.collab;
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, app) = desktop_test_frame(
        fixture.workspace,
        egui::vec2(1320., 930.),
        None,
        client,
        true,
    );
    app.borrow_mut()
        .set_e2ee_credential_store(fixture.first_store);
    app.borrow_mut().open_encryption_settings();
    render(vec![]);
    let screen = render(vec![]);
    let confirmation = click_preview(&mut render, preview_text(&screen, "Revoke device"));
    preview_text(&confirmation, "Phone · device-two · Needs verification");
    let revoked = click_preview(
        &mut render,
        preview_text(&confirmation, "Confirm device revocation"),
    );
    preview_text(&revoked, "Phone · device-two · Revoked");
}

#[test]
fn incremental_edit_propagates_revision_for_following_structural_save() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;
    use std::time::{Duration, Instant};

    let directory = common::temp_dir("revision-structural");
    let workspace_path = directory.join("workspace.json");
    let collab_path = directory.join("collab.json");
    let mut workspace = Workspace::seed("Revision workspace");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Revision home".into();
    let server =
        WorkspaceServer::with_paths(workspace.clone(), workspace_path.clone(), collab_path)
            .expect("persistent server");
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, _app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Revision home"));
    let edited = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" edited".into()),
    ]);
    preview_page_title(&edited, "Revision home edited");
    let shows_saved = |output: &egui::FullOutput| {
        text_shape(
            output.shapes.iter().map(|shape| &shape.shape),
            "Local changes saved.",
        )
        .is_some()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !shows_saved(&render(vec![])) {
        assert!(
            Instant::now() < deadline,
            "incremental page edit never confirmed"
        );
        std::thread::yield_now();
    }
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    render(vec![
        Event::PointerMoved(egui::pos2(400.0, 40.0)),
        Event::ModifiersChanged(ctrl),
        Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        },
    ]);
    render(vec![
        Event::ModifiersChanged(Modifiers::NONE),
        Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let _ = render(vec![]);
        if ion_of_notes::store::load(&workspace_path)
            .ok()
            .is_some_and(|saved| {
                saved
                    .pages
                    .iter()
                    .any(|page| page.title == "Revision home edited (copy)")
            })
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "structural change after an incremental edit did not persist"
        );
        std::thread::yield_now();
    }
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn comment_submission_registry_is_bounded_protected_and_session_scoped() {
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use ion_of_notes::ui::CommentSubmissionRegistry;
    use std::time::{Duration, Instant};

    fn input(text: &str) -> CommentInput {
        CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text(text)],
            attachments: Vec::new(),
            display_name: None,
        }
    }

    let mut registry = CommentSubmissionRegistry::new();
    registry.switch_scope("workspace-a|owner|local");
    registry.configure(2, 4096, Duration::from_secs(60));
    let first_input = input("first");
    let first_key = registry.key_for("p-home", &first_input, None);
    assert_ne!(
        first_key,
        registry.key_for("p-home", &input("second"), None),
        "different intents use distinct digest identities"
    );
    let first = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("first intent");
    let second_input = input("second");
    let second_key = registry.key_for("p-home", &second_input, None);
    let _second = registry
        .begin(
            second_key.clone(),
            second_input.clone(),
            None,
            Instant::now(),
        )
        .expect("second intent");
    let third_input = input("third");
    let third_key = registry.key_for("p-home", &third_input, None);
    assert!(
        registry
            .begin(third_key.clone(), third_input.clone(), None, Instant::now())
            .is_err(),
        "in-flight entries cannot be evicted for a new intent"
    );
    registry.store_settled_failure(first_key.clone(), first);
    let _third = registry
        .begin(third_key.clone(), third_input.clone(), None, Instant::now())
        .expect("settled entry is evicted under pressure");
    let stats = registry.stats(Instant::now());
    assert!(stats.entries <= 2);
    assert!(stats.evicted >= 1);
    assert_eq!(stats.in_flight, 2);
    assert!(registry.complete(&second_key));
    assert!(registry.complete(&third_key));
    assert_eq!(registry.stats(Instant::now()).entries, 0);

    let retained = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("fresh intent");
    registry.store_settled_failure(first_key.clone(), retained);
    registry.configure(2, 4096, Duration::from_secs(0));
    let stats = registry.stats(Instant::now());
    assert_eq!(stats.entries, 0, "expired settled intent is pruned");
    assert!(stats.expired >= 1);

    let scoped = registry
        .begin(first_key, first_input, None, Instant::now())
        .expect("scoped intent");
    registry.store_settled_failure(registry.key_for("p-home", &input("first"), None), scoped);
    registry.switch_scope("workspace-b|owner|local");
    assert_eq!(registry.stats(Instant::now()).entries, 0);
}

#[test]
fn immediate_ctrl_d_duplicates_the_typed_page_content() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;
    use std::time::{Duration, Instant};

    let directory = common::temp_dir("duplicate-after-typing");
    let workspace_path = directory.join("workspace.json");
    let collab_path = directory.join("collab.json");
    let mut workspace = Workspace::seed("Duplicate typing workspace");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Typed home".into();
    let server =
        WorkspaceServer::with_paths(workspace.clone(), workspace_path.clone(), collab_path)
            .expect("persistent server");
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let (_, mut render, _app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Typed home"));
    let edited = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" freshly typed".into()),
    ]);
    preview_page_title(&edited, "Typed home freshly typed");
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    render(vec![
        Event::PointerMoved(egui::pos2(400.0, 40.0)),
        Event::ModifiersChanged(ctrl),
        Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        },
    ]);
    render(vec![
        Event::ModifiersChanged(Modifiers::NONE),
        Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let _ = render(vec![]);
        if ion_of_notes::store::load(&workspace_path)
            .ok()
            .is_some_and(|saved| {
                saved
                    .pages
                    .iter()
                    .any(|page| page.title == "Typed home freshly typed (copy)")
            })
        {
            break;
        }
        if Instant::now() >= deadline {
            let saved = ion_of_notes::store::load(&workspace_path)
                .ok()
                .map(|saved| {
                    saved
                        .pages
                        .iter()
                        .map(|page| page.title.clone())
                        .collect::<Vec<_>>()
                });
            panic!("Ctrl+D did not duplicate the freshly typed content: {saved:?}");
        }
        std::thread::yield_now();
    }
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn comment_submission_registry_protects_unknown_outcomes_and_accounts_budget() {
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use ion_of_notes::ui::CommentSubmissionRegistry;
    use std::time::{Duration, Instant};

    fn input(text: &str) -> CommentInput {
        CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text(text)],
            attachments: Vec::new(),
            display_name: None,
        }
    }

    let mut registry = CommentSubmissionRegistry::new();
    registry.switch_scope("workspace-a|owner|local");
    registry.configure(2, 4096, Duration::from_secs(60));
    let first_input = input("uncertain outcome");
    let first_key = registry.key_for("p-home", &first_input, None);
    let first = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("first intent");
    let second_input = input("in flight");
    let second_key = registry.key_for("p-home", &second_input, None);
    let _second = registry
        .begin(
            second_key.clone(),
            second_input.clone(),
            None,
            Instant::now(),
        )
        .expect("second intent");
    registry.store_failure(first_key.clone(), first.clone());
    assert!(
        !registry.may_evict(&first_key),
        "an outcome-unknown submission must not be evicted"
    );
    let third_key = registry.key_for("p-home", &input("third"), None);
    assert!(
        registry
            .begin(third_key.clone(), input("third"), None, Instant::now())
            .is_err(),
        "unknown outcomes and in-flight submissions both apply backpressure"
    );
    let resumed = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("unknown submission remains resumable");
    assert_eq!(
        resumed.operation_id, first.operation_id,
        "retaining the unknown outcome preserves idempotency"
    );

    registry.configure(2, 1200, Duration::from_secs(60));
    let mut oversized = resumed.clone();
    oversized.input.rich_text = vec![RichText::text("x".repeat(4096))];
    let before = registry.stats(Instant::now());
    registry.store_failure(first_key.clone(), oversized);
    let after = registry.stats(Instant::now());
    assert!(
        after.bytes <= after.max_bytes,
        "progress updates must not exceed the configured byte budget: {after:?}"
    );
    assert_eq!(after.entries, before.entries);
    let preserved = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("over-budget progress keeps the prior idempotent submission");
    assert_eq!(preserved.operation_id, first.operation_id);
}

#[test]
fn workspace_conflicts_suspend_autosave_until_explicit_resolution() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    for keep in ["local", "remote"] {
        let mut base = Workspace::seed(&format!("conflict autosave {keep}"));
        base.settings.landing_page = Some("p-home".into());
        base.page_mut("p-home").unwrap().title = "Conflict home".into();
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            base.clone(),
        ))));
        let (_, mut render, app) =
            desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
        render(vec![]);
        let initial = render(vec![]);
        click_preview(&mut render, preview_page_title(&initial, "Conflict home"));
        let _ = render(vec![
            Event::Key {
                key: Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            Event::Text(" local draft".into()),
        ]);
        let mut confirmed = base.clone();
        confirmed.page_mut("p-home").unwrap().title = "Remote peer".into();
        confirmed.bump_version();
        app.borrow_mut().apply_workspace_confirmation(confirmed);
        assert_eq!(
            app.borrow().editor_save_state(),
            ion_of_notes::ui::EditorSaveState::Conflicted
        );
        assert!(
            app.borrow()
                .workspace_conflicts()
                .iter()
                .any(|conflict| conflict.resource == "page.p-home" && conflict.field == "title")
        );
        assert_eq!(
            app.borrow()
                .active_workspace()
                .page("p-home")
                .unwrap()
                .title,
            "Conflict home local draft"
        );
        let _ = render(vec![]);
        assert_eq!(
            app.borrow().editor_save_state(),
            ion_of_notes::ui::EditorSaveState::Conflicted,
            "autosave must remain suspended while the conflict is unresolved"
        );
        let resolved = if keep == "local" {
            app.borrow_mut().resolve_workspace_conflicts_keep_local()
        } else {
            app.borrow_mut().resolve_workspace_conflicts_keep_remote()
        };
        assert!(resolved);
        assert!(app.borrow().workspace_conflicts().is_empty());
        let expected = if keep == "local" {
            "Conflict home local draft"
        } else {
            "Remote peer"
        };
        assert_eq!(
            app.borrow()
                .active_workspace()
                .page("p-home")
                .unwrap()
                .title,
            expected
        );
        assert_ne!(
            app.borrow().editor_save_state(),
            ion_of_notes::ui::EditorSaveState::Conflicted
        );
    }
}

#[test]
fn repeated_workspace_confirmation_keeps_unresolved_conflict() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    let mut base = Workspace::seed("repeat conflict");
    base.settings.landing_page = Some("p-home".into());
    base.page_mut("p-home").unwrap().title = "Conflict home".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Conflict home"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local draft".into()),
    ]);
    let mut confirmed = base.clone();
    confirmed.page_mut("p-home").unwrap().title = "Remote peer".into();
    confirmed.bump_version();
    app.borrow_mut()
        .apply_workspace_confirmation(confirmed.clone());
    assert_eq!(
        app.borrow().editor_save_state(),
        ion_of_notes::ui::EditorSaveState::Conflicted
    );
    app.borrow_mut().apply_workspace_confirmation(confirmed);
    assert_eq!(
        app.borrow().editor_save_state(),
        ion_of_notes::ui::EditorSaveState::Conflicted,
        "reapplying a confirmation must not clear an unresolved conflict"
    );
    assert!(
        app.borrow()
            .workspace_conflicts()
            .iter()
            .any(|conflict| conflict.resource == "page.p-home" && conflict.field == "title")
    );
    let _ = render(vec![]);
    assert_eq!(
        app.borrow()
            .active_workspace()
            .page("p-home")
            .unwrap()
            .title,
        "Conflict home local draft",
        "local draft survives repeated confirmations"
    );
}

#[test]
fn keep_remote_resolution_removes_remotely_deleted_page() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    let mut base = Workspace::seed("remote deletion conflict");
    base.settings.landing_page = Some("p-home".into());
    base.page_mut("p-home").unwrap().title = "Deleted home".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Deleted home"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local".into()),
    ]);
    let mut confirmed = base.clone();
    confirmed.remove_page("p-home").expect("remote deletion");
    confirmed.bump_version();
    app.borrow_mut().apply_workspace_confirmation(confirmed);
    assert!(
        app.borrow()
            .workspace_conflicts()
            .iter()
            .any(|conflict| conflict.resource == "page.p-home" && conflict.field == "deleted")
    );
    assert!(app.borrow_mut().resolve_workspace_conflicts_keep_remote());
    assert!(
        app.borrow().active_workspace().page("p-home").is_none(),
        "choosing the remote version must remove the remotely deleted page"
    );
    assert!(app.borrow().workspace_conflicts().is_empty());
}

#[test]
fn save_conflict_copy_reidentifies_internal_block_references() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::ConflictResolution;

    let mut base = Workspace::seed("conflict copy identity");
    base.settings.landing_page = Some("p-home".into());
    let mut original = base.page("p-home").unwrap().clone();
    original.title = "Copy source".into();
    original.blocks[1]
        .children
        .push(ion_of_notes::model::Block::new(
            "nested-child",
            ion_of_notes::model::BlockKind::Paragraph,
            "nested",
        ));
    *base.page_mut("p-home").unwrap() = original;
    let original_block_ids: Vec<String> = base
        .page("p-home")
        .unwrap()
        .blocks
        .iter()
        .flat_map(|block| {
            std::iter::once(block.id.clone())
                .chain(block.children.iter().map(|child| child.id.clone()))
        })
        .collect();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Copy source"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local".into()),
    ]);
    let mut confirmed = base.clone();
    confirmed.page_mut("p-home").unwrap().title = "Remote source".into();
    confirmed.bump_version();
    app.borrow_mut().apply_workspace_confirmation(confirmed);
    assert!(
        app.borrow_mut()
            .resolve_workspace_conflicts(ConflictResolution::SaveAsCopy)
    );
    let app_ref = app.borrow();
    let workspace = app_ref.active_workspace();
    assert_eq!(
        workspace.page("p-home").unwrap().title,
        "Remote source",
        "save-as-copy resolves conflicted page to remote"
    );
    let copy = workspace
        .pages
        .iter()
        .find(|page| page.title == "Copy source local (conflict copy)")
        .expect("conflict copy");
    assert_ne!(copy.id, "p-home");
    assert!(copy.parent.is_none());
    let mut fresh_ids = std::collections::HashSet::new();
    let mut parent_refs = Vec::new();
    for block in &copy.blocks {
        assert!(
            !original_block_ids.contains(&block.id),
            "copy block ids must be fresh"
        );
        assert!(fresh_ids.insert(block.id.clone()));
        if let Some(parent) = &block.parent_block {
            parent_refs.push(parent.clone());
        }
        for child in &block.children {
            assert!(!original_block_ids.contains(&child.id));
            assert!(fresh_ids.insert(child.id.clone()));
            if let Some(parent) = &child.parent_block {
                parent_refs.push(parent.clone());
            }
        }
    }
    for parent in parent_refs {
        assert!(
            fresh_ids.contains(&parent),
            "parent_block references must point to fresh copy blocks"
        );
    }
}

#[test]
fn conventional_conflict_panel_compares_and_confirms_remote_resolution() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    let mut base = Workspace::seed("conflict panel");
    base.settings.landing_page = Some("p-home".into());
    base.page_mut("p-home").unwrap().title = "Panel base".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Panel base"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local".into()),
    ]);
    let mut confirmed = base.clone();
    confirmed.page_mut("p-home").unwrap().title = "Panel remote".into();
    confirmed.bump_version();
    app.borrow_mut().apply_workspace_confirmation(confirmed);
    let conflict_panel = render(vec![]);
    assert!(preview_has_text(&conflict_panel, "Conflicting changes"));
    assert!(preview_has_text(&conflict_panel, "Keep my version"));
    click_preview(
        &mut render,
        preview_text(&conflict_panel, "Compare versions"),
    );
    let comparison = render(vec![]);
    assert!(preview_has_text(&comparison, "Your version"));
    assert!(preview_has_text(&comparison, "Server version"));
    assert!(preview_has_text(&comparison, "Panel base local"));
    assert!(preview_has_text(&comparison, "Panel remote"));
    click_preview(&mut render, preview_text(&comparison, "Use remote version"));
    let confirmation = render(vec![]);
    assert!(preview_has_text(
        &confirmation,
        "Discard local drafts and use the remote version?"
    ));
    click_preview(&mut render, preview_text(&confirmation, "Cancel"));
    let cancelled = render(vec![]);
    assert!(app.borrow().editor_save_state() == ion_of_notes::ui::EditorSaveState::Conflicted);
    assert!(
        preview_has_text(&cancelled, "Use remote version"),
        "cancel returns to the conflict panel without resolving"
    );
    click_preview(&mut render, preview_text(&cancelled, "Use remote version"));
    let confirmation = render(vec![]);
    click_preview(
        &mut render,
        preview_text(&confirmation, "Confirm use remote version"),
    );
    let resolved = render(vec![]);
    assert!(!preview_has_text(&resolved, "Conflicting changes"));
    assert!(app.borrow().workspace_conflicts().is_empty());
    assert_eq!(
        app.borrow()
            .active_workspace()
            .page("p-home")
            .unwrap()
            .title,
        "Panel remote"
    );
}

#[test]
fn conflict_panel_keyboard_shortcuts_control_resolution() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    let mut base = Workspace::seed("conflict keyboard");
    base.settings.landing_page = Some("p-home".into());
    base.page_mut("p-home").unwrap().title = "Keyboard base".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Keyboard base"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local".into()),
    ]);
    let mut confirmed = base.clone();
    confirmed.page_mut("p-home").unwrap().title = "Keyboard remote".into();
    confirmed.bump_version();
    app.borrow_mut().apply_workspace_confirmation(confirmed);
    let panel = render(vec![]);
    click_preview(&mut render, preview_text(&panel, "Use remote version"));
    render(vec![]);
    assert!(!app.borrow().workspace_conflicts().is_empty());
    render(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(!app.borrow().workspace_conflicts().is_empty());
    let panel = render(vec![]);
    click_preview(&mut render, preview_text(&panel, "Use remote version"));
    render(vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::NONE
        },
    }]);
    assert!(app.borrow().workspace_conflicts().is_empty());
    assert_eq!(
        app.borrow()
            .active_workspace()
            .page("p-home")
            .unwrap()
            .title,
        "Keyboard remote"
    );
    let _ = render(vec![]);
}

#[test]
fn title_conflict_followed_by_remote_deletion_resolves_keep_remote() {
    use egui::{Event, Key, Modifiers};
    use ion_of_notes::app::DesktopApi;

    let mut base = Workspace::seed("sequential conflict delete");
    base.settings.landing_page = Some("p-home".into());
    base.page_mut("p-home").unwrap().title = "Sequential base".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        base.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(base.clone(), egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    let initial = render(vec![]);
    click_preview(&mut render, preview_page_title(&initial, "Sequential base"));
    let _ = render(vec![
        Event::Key {
            key: Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text(" local".into()),
    ]);
    let mut remote_title = base.clone();
    remote_title.page_mut("p-home").unwrap().title = "Sequential remote".into();
    remote_title.bump_version();
    app.borrow_mut()
        .apply_workspace_confirmation(remote_title.clone());
    let mut remote_deleted = base.clone();
    remote_deleted.remove_page("p-home").expect("remove page");
    remote_deleted.bump_version();
    app.borrow_mut()
        .apply_workspace_confirmation(remote_deleted);
    assert!(
        app.borrow()
            .workspace_conflicts()
            .iter()
            .any(|conflict| conflict.resource == "page.p-home" && conflict.field == "deleted")
    );
    assert!(
        !app.borrow()
            .workspace_conflicts()
            .iter()
            .any(|conflict| conflict.resource == "page.p-home" && conflict.field == "title"),
        "superseded title conflict must be normalized"
    );
    assert!(
        app.borrow_mut().resolve_workspace_conflicts_keep_remote(),
        "remote deletion must resolve after title conflict"
    );
    assert!(app.borrow().active_workspace().page("p-home").is_none());
    assert!(app.borrow().workspace_conflicts().is_empty());
}

#[test]
fn uncertain_submission_stays_protected_when_retry_cannot_be_queued() {
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use ion_of_notes::ui::CommentSubmissionRegistry;
    use std::time::{Duration, Instant};

    fn input(text: &str) -> CommentInput {
        CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text(text)],
            attachments: Vec::new(),
            display_name: None,
        }
    }

    let first_input = input("already committed maybe");
    let mut registry = CommentSubmissionRegistry::new();
    registry.switch_scope("workspace-a|owner|local");
    registry.configure(1, 4096, Duration::from_secs(60));
    let first_key = registry.key_for("p-home", &first_input, None);
    let first = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("first intent");
    registry.store_failure(first_key.clone(), first.clone());
    assert!(!registry.may_evict(&first_key));
    let resumed = registry
        .begin(first_key.clone(), first_input.clone(), None, Instant::now())
        .expect("retry begins");
    assert_eq!(resumed.operation_id, first.operation_id);
    registry.store_settled_failure(first_key.clone(), resumed);
    assert!(
        !registry.may_evict(&first_key),
        "a retry that never reached the worker cannot settle a previous outcome-unknown submission"
    );
    let second_key = registry.key_for("p-home", &input("other"), None);
    assert!(
        registry
            .begin(second_key.clone(), input("other"), None, Instant::now())
            .is_err(),
        "protected uncertain entry must apply backpressure instead of eviction"
    );
    let stats = registry.stats(Instant::now());
    assert_eq!(stats.entries, 1);
    assert_eq!(stats.in_flight, 0);
    assert_eq!(stats.outcome_unknown, 1);
    let final_retry = registry
        .begin(first_key.clone(), first_input, None, Instant::now())
        .expect("uncertain entry remains resumable");
    assert_eq!(final_retry.operation_id, first.operation_id);
}

#[test]
fn comment_submission_budget_reserves_recovery_progress() {
    use ion_of_notes::client::CommentSubmissionState;
    use ion_of_notes::model::{
        AttachmentInput, CommentInput, FileUpload, ParentDto, RichText, UploadStatus,
    };
    use ion_of_notes::ui::CommentSubmissionRegistry;
    use std::time::{Duration, Instant};

    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("attachment recovery")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut registry = CommentSubmissionRegistry::new();
    registry.switch_scope("workspace-a|owner|local");
    registry.configure(1, 4096, Duration::from_secs(60));
    let key = registry.key_for("p-home", &input, Some("/tmp/attachment.bin"));
    let mut submission = registry
        .begin(
            key.clone(),
            input.clone(),
            Some("/tmp/attachment.bin".into()),
            Instant::now(),
        )
        .expect("begin");
    let initial_bytes = registry.stats(Instant::now()).bytes;
    registry.configure(1, initial_bytes, Duration::from_secs(60));
    let upload = FileUpload {
        object: "file_upload".into(),
        id: "upload-recovery-id".into(),
        created_time: "now".into(),
        last_edited_time: "now".into(),
        expiry_time: None,
        status: UploadStatus::Uploaded,
        completed: true,
        filename: Some("attachment.bin".into()),
        content_type: None,
        content_length: Some(10),
        upload_url: None,
        complete_url: None,
        created_by: Some("m-owner".into()),
        page_id: Some("p-home".into()),
    };
    submission.created_upload = Some(upload.clone());
    submission.confirmed_upload = Some(upload);
    submission.attachment = Some(AttachmentInput {
        file_upload_id: "upload-recovery-id".into(),
    });
    submission.attachment_digest = Some([7; 32]);
    submission.attachment_content_length = Some(10);
    submission.send_pending_fingerprint = Some([9; 32]);
    submission.state = CommentSubmissionState::UploadCompleted;
    registry.store_failure(key.clone(), submission);
    let stats = registry.stats(Instant::now());
    assert!(stats.bytes <= stats.max_bytes, "{stats:?}");
    assert_eq!(stats.outcome_unknown, 1);
    let resumed = registry
        .begin(
            key,
            input,
            Some("/tmp/attachment.bin".into()),
            Instant::now(),
        )
        .expect("resume retained progress");
    assert_eq!(
        resumed
            .confirmed_upload
            .as_ref()
            .map(|upload| upload.id.as_str()),
        Some("upload-recovery-id"),
        "budget pressure must retain confirmed upload progress for recovery"
    );
    assert_eq!(
        resumed
            .attachment
            .as_ref()
            .map(|item| item.file_upload_id.as_str()),
        Some("upload-recovery-id")
    );
    assert_eq!(resumed.state, CommentSubmissionState::UploadCompleted);
}

#[test]
fn local_comment_rejections_do_not_fill_or_block_the_registry() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};

    let workspace = Workspace::seed("local comment rejection");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let (_, mut render, app) =
        desktop_test_frame(workspace, egui::vec2(1320.0, 930.0), None, client, false);
    render(vec![]);
    for index in 0..64 {
        let input = CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text(format!("missing attachment {index}"))],
            attachments: Vec::new(),
            display_name: None,
        };
        assert!(!app.borrow_mut().submit_comment(
            input,
            Some(format!("/tmp/missing-comment-attachment-{index}.bin")),
            "p-home",
        ));
    }
    let stats = app.borrow_mut().comment_submission_stats();
    assert_eq!(
        stats.entries, 0,
        "local pre-request rejections must not retain protected unknown intents: {stats:?}"
    );
    assert_eq!(stats.outcome_unknown, 0);
    let valid = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("valid after local rejections")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(
        app.borrow_mut().submit_comment(valid, None, "p-home"),
        "local rejections must not block a valid submission"
    );
}
