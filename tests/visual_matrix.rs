//! Layout regressions through the production frame, without a native display.

use egui::{Event, Key, Modifiers, Rect, Shape, Vec2};
use ion_of_notes::app::DesktopApi;
use ion_of_notes::app::platform::{MIN_TOUCH_TARGET, Platform, touch_target_satisfied};
use ion_of_notes::client::Client;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::ui::IonOfNotesApp;

// Each scenario changes the process-wide translation locale.
static VISUAL_LOCALE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_visual_locale() -> std::sync::MutexGuard<'static, ()> {
    VISUAL_LOCALE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

mod common;

fn text_rect(shape: &Shape, label: &str) -> Option<Rect> {
    match shape {
        Shape::Vec(children) => children.iter().find_map(|shape| text_rect(shape, label)),
        Shape::Text(text) if text.galley.text() == label => {
            Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))
        }
        _ => None,
    }
}

fn shortcut(key: Key, shift: bool) -> Vec<Event> {
    let modifiers = Modifiers {
        ctrl: true,
        command: true,
        shift,
        ..Default::default()
    };
    vec![
        Event::PointerMoved(egui::pos2(400.0, 40.0)),
        Event::ModifiersChanged(modifiers),
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]
}

#[test]
fn android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::Role;
    assert_eq!(MIN_TOUCH_TARGET, 44.0);
    assert!(touch_target_satisfied(MIN_TOUCH_TARGET));
    assert!(!touch_target_satisfied(MIN_TOUCH_TARGET - 0.1));
    assert!(Platform::Android.capabilities().touch_input);
    for (locale, width, height, scale) in [
        ("en", 1280.0, 800.0, 1.0),
        ("pt-BR", 1600.0, 1000.0, 1.5),
        ("eo", 960.0, 600.0, 2.0),
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut workspace = Workspace::seed("Android tablet fixture");
        workspace.settings.landing_page = Some("p-home".into());
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
        ion_of_notes::i18n::set_locale(locale);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
        let mut render = |events| {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            output.textures_delta.clear();
            output
        };
        render(vec![]);
        let frame_output = render(vec![]);
        visible_text(&frame_output, screen, &ion_of_notes::i18n::t("share"));
        visible_text(&frame_output, screen, "Getting Started");
        let update = frame_output
            .platform_output
            .accesskit_update
            .expect("accessibility tree");
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        for expected in [
            ion_of_notes::i18n::t("share"),
            ion_of_notes::i18n::t("more"),
        ] {
            assert!(
                labels.iter().any(|label| label == &expected),
                "{locale} at {width}x{height}@{scale}: missing accessible action {expected:?}"
            );
        }
        assert!(
            update
                .nodes
                .iter()
                .all(|(_, node)| node.role() != Role::Button || node.label().is_some()),
            "{locale}: unnamed accessibility button"
        );
        render(shortcut(Key::Comma, false));
        render(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        let settings = render(vec![]);
        let preferences_label = ion_of_notes::i18n::t("preferences");
        let settings_labels: Vec<String> = settings
            .platform_output
            .accesskit_update
            .expect("settings accessibility tree")
            .nodes
            .into_iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        assert!(
            settings_labels
                .iter()
                .any(|label| label == &preferences_label),
            "{locale} at {width}x{height}@{scale}: keyboard shortcut did not open the shared settings surface"
        );
        render(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
}

#[test]
fn finger_swipe_scrolls_document_without_selecting_blocks() {
    let _locale_guard = lock_visual_locale();
    for block_count in [8, 60] {
        exercise_document_touch_swipe(block_count);
    }
}

fn exercise_document_touch_swipe(block_count: usize) {
    use ion_of_notes::model::{Block, BlockKind};

    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut workspace = Workspace::seed("Touch scrolling fixture");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().blocks = (1..=block_count)
        .map(|index| {
            let kind = if index % 3 == 0 {
                BlockKind::Heading3
            } else {
                BlockKind::Paragraph
            };
            Block::new(format!("swipe-{index}"), kind, format!("Touch row {index}"))
        })
        .collect();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 800.0));
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let touch = |phase, pos| Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(0),
        phase,
        pos,
        force: None,
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };

    render(vec![]);
    let idle = egui::pos2(1.0, 400.0);
    render(vec![
        touch(egui::TouchPhase::Start, idle),
        Event::PointerMoved(idle),
        button(idle, true),
    ]);
    render(vec![
        touch(egui::TouchPhase::End, idle),
        button(idle, false),
        Event::PointerGone,
    ]);
    let label = "Touch row 8";
    let start = visible_text(&render(vec![]), screen, label).center();
    let end = start - egui::vec2(0.0, 140.0);
    render(vec![
        touch(egui::TouchPhase::Start, start),
        Event::PointerMoved(start),
        button(start, true),
    ]);
    let middle = start.lerp(end, 0.5);
    render(vec![
        touch(egui::TouchPhase::Move, middle),
        Event::PointerMoved(middle),
    ]);
    let moving = render(vec![
        touch(egui::TouchPhase::Move, end),
        Event::PointerMoved(end),
    ]);
    render(vec![
        touch(egui::TouchPhase::End, end),
        button(end, false),
        Event::PointerGone,
    ]);
    let after = render(vec![]);
    assert!(
        !after
            .shapes
            .iter()
            .any(|shape| text_rect(&shape.shape, "Mixed").is_some()),
        "a finger swipe opened the cross-block selection toolbar"
    );
    if block_count > 8 {
        assert!(
            visible_text(&moving, screen, label).center().y < start.y - 40.0,
            "the document did not scroll with the finger"
        );
    }
}

#[test]
fn desktop_header_layout_survives_theme_locale_and_scale_changes() {
    let _locale_guard = lock_visual_locale();
    for (locale, width, scale, dark, collapsed, locked) in [
        ("en", 760.0, 1.0, true, false, false),
        ("pt-BR", 760.0, 1.5, false, true, true),
        ("eo", 1024.0, 1.25, false, false, false),
        ("en", 1500.0, 1.5, true, true, true),
    ] {
        let mut workspace = Workspace::seed(&"An unusually long workspace title ".repeat(8));
        workspace.settings.landing_page = Some("p-home".into());
        let page = workspace.page_mut("p-home").unwrap();
        page.title = "A long document title with multiple words ".repeat(12);
        page.locked = locked;

        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
        ion_of_notes::i18n::set_locale(locale);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 680.0));
        let mut render = |events| {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            output.textures_delta.clear();
            output
        };
        render(vec![]);
        if !dark {
            render(shortcut(Key::L, true));
        }
        if collapsed {
            render(shortcut(Key::Backslash, false));
        }
        let output = render(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        assert_eq!(ctx.theme() == egui::Theme::Dark, dark, "{locale}");
        assert_eq!(output.pixels_per_point, scale, "{locale}");
        let label = ion_of_notes::i18n::t("share");
        let (clip, text) = output
            .shapes
            .iter()
            .find_map(|shape| text_rect(&shape.shape, &label).map(|text| (shape.clip_rect, text)))
            .expect("visible Share action");
        assert!(screen.expand(1.0).contains_rect(text), "{locale}: {text:?}");
        assert!(
            clip.expand(1.0).contains_rect(text),
            "{locale}: {clip:?} clips {text:?}"
        );
    }
}

fn visible_text(output: &egui::FullOutput, screen: Rect, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|shape| {
            let ink = text_rect(&shape.shape, label)?;
            (screen.expand(1.0).contains_rect(ink)
                && shape.clip_rect.expand(1.0).contains_rect(ink))
            .then_some(ink)
        })
        .unwrap_or_else(|| panic!("missing or clipped label {label}"))
}

#[test]
fn first_run_defers_local_storage_until_the_user_chooses_it() {
    let _locale_guard = lock_visual_locale();
    for (choice, persistent) in [
        ("Use a local workspace", true),
        ("Continue anonymously", false),
    ] {
        let directory = common::temp_dir("first-run-choice");
        let workspace_path = directory.join("workspace.json");
        let session = ion_of_notes::app::desktop_session::DesktopSession::new(
            workspace_path.clone(),
            directory.join("collab.json"),
        );
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut app = IonOfNotesApp::with_desktop_session(&cc, None, session);
        ion_of_notes::i18n::set_locale("en");
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
        let mut render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut app, ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        assert!(!workspace_path.exists());
        render(vec![]);
        let click = |render: &mut dyn FnMut(Vec<Event>) -> egui::FullOutput, pos| {
            let button = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            render(vec![Event::PointerMoved(pos), button(true)]);
            render(vec![button(false)]);
            render(vec![]);
        };
        let server = visible_text(&render(vec![]), screen, "Connect to a self-hosted server");
        click(&mut render, server.center());
        visible_text(&render(vec![]), screen, "Server URL");
        visible_text(&render(vec![]), screen, "Continue");
        let back = visible_text(&render(vec![]), screen, "Back");
        click(&mut render, back.center());
        let selection = visible_text(&render(vec![]), screen, choice);
        click(&mut render, selection.center());
        let desktop = render(vec![]);
        visible_text(&desktop, screen, "Overview");
        assert!(
            desktop
                .shapes
                .iter()
                .all(|shape| { text_rect(&shape.shape, "Welcome to ion-of-notes").is_none() })
        );
        assert_eq!(workspace_path.exists(), persistent);
    }
}

#[test]
fn workspace_switcher_footer_displays_workspace_identity() {
    let _locale_guard = lock_visual_locale();
    let mut workspace = Workspace::seed("Research Atelier");
    workspace.settings.icon = "Q".into();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let output = render(vec![]);
    let footer = Rect::from_min_max(egui::pos2(0.0, 685.0), egui::pos2(265.0, 740.0));
    for label in ["Research Atelier", "Q"] {
        assert!(
            output.shapes.iter().any(|shape| {
                text_rect(&shape.shape, label).is_some_and(|ink| footer.contains_rect(ink))
            }),
            "missing footer identity {label}"
        );
    }
    let button = |pos: egui::Pos2, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    let hit = |pos: egui::Pos2, render: &mut dyn FnMut(Vec<Event>) -> egui::FullOutput| {
        render(vec![Event::PointerMoved(pos), button(pos, true)]);
        render(vec![button(pos, false)]);
        render(vec![]);
    };
    let position = output
        .shapes
        .iter()
        .find_map(|shape| {
            text_rect(&shape.shape, "Research Atelier").filter(|ink| footer.contains_rect(*ink))
        })
        .unwrap()
        .center();
    hit(position, &mut render);
    render(vec![]);
    let create = visible_text(&render(vec![]), screen, "Create new workspace");
    hit(create.center(), &mut render);
    let output = render(vec![]);
    visible_text(&output, screen, "Workspace icon");
    let icon_button = output
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .find(|(_, node)| {
            node.role() == egui::accesskit::Role::Button && node.label() == Some("Workspace icon")
        })
        .expect("named icon picker button")
        .0;
    render(vec![Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: icon_button,
            data: None,
        },
    )]);
    render(vec![]);
    visible_text(&render(vec![]), screen, "Upload image…");
}

#[test]
fn workspace_logout_opens_the_sign_in_popup_steps() {
    let _locale_guard = lock_visual_locale();
    let workspace = Workspace::seed("Workspace before signing out");
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    let directory = common::temp_dir("logout-to-login");
    let workspace_file = directory.join("workspace.json");
    app.set_desktop_session(ion_of_notes::app::desktop_session::DesktopSession::new(
        workspace_file.clone(),
        directory.join("collab.json"),
    ));
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
    let mut time = 0.0;
    let mut render = |events| {
        time += 0.25;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let click = |pos, render: &mut dyn FnMut(Vec<Event>) -> egui::FullOutput| {
        let button = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(pos), button(true)]);
        render(vec![button(false)]);
        render(vec![]);
    };
    render(vec![]);
    let footer = render(vec![])
        .shapes
        .iter()
        .filter_map(|shape| text_rect(&shape.shape, "Workspace before signing out"))
        .find(|rect| rect.top() > 680.0 && rect.left() < 265.0)
        .unwrap();
    click(footer.center(), &mut render);
    let logout = visible_text(&render(vec![]), screen, "Log out");
    click(logout.center(), &mut render);
    for _ in 0..5 {
        render(vec![]);
    }
    let popup = render(vec![]);
    visible_text(&popup, screen, "Welcome to ion-of-notes");
    assert!(
        popup
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, "Search settings").is_none()),
        "logout keeps the settings window closed"
    );
    let server = visible_text(&render(vec![]), screen, "Connect to a self-hosted server");
    click(server.center(), &mut render);
    let server_step = render(vec![]);
    visible_text(&server_step, screen, "Server URL");
    let continue_button = visible_text(&server_step, screen, "Continue");
    click(continue_button.center(), &mut render);
    let credentials = render(vec![]);
    visible_text(&credentials, screen, "Sign in");
    visible_text(&credentials, screen, "Connect");
    let back = visible_text(&render(vec![]), screen, "Back");
    click(back.center(), &mut render);
    visible_text(&render(vec![]), screen, "Server URL");
    assert!(!workspace_file.exists());
}

#[test]
fn sidebar_page_actions_precede_document_tabs_in_keyboard_traversal() {
    let _locale_guard = lock_visual_locale();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let workspace = Workspace::seed("Keyboard fixture");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1100.0, 780.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update
    };
    let mut labels = std::collections::HashMap::new();
    let mut ordered = Vec::new();
    for index in 0..65 {
        let events = if index == 0 {
            vec![]
        } else {
            vec![Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]
        };
        if let Some(update) = render(events) {
            for (id, node) in update.nodes {
                if let Some(label) = node.label() {
                    labels.insert(id, label.to_owned());
                }
            }
            if let Some(label) = labels.get(&update.focus) {
                ordered.push(label.clone());
            }
        }
        render(vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
    assert!(
        ordered
            .windows(4)
            .any(|row| row == ["Projects", "Expand subpages", "Add a page", "More"]),
        "{ordered:?}"
    );
    let project = ordered
        .iter()
        .position(|label| label == "Projects")
        .unwrap();
    let close = ordered
        .iter()
        .position(|label| label == "Close tab")
        .unwrap();
    assert!(project < close, "{ordered:?}");
    assert!(
        !ordered.iter().any(|label| matches!(
            label.as_str(),
            "Minimize window" | "Maximize window" | "Close window"
        )),
        "{ordered:?}"
    );
}

#[test]
fn sidebar_move_to_keeps_the_parent_menu_open() {
    let _locale_guard = lock_visual_locale();
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let workspace = Workspace::seed("Menu fixture");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1100.0, 780.0));
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let pos = visible_text(&render(vec![]), screen, "Projects").center();
    let click = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Secondary,
        modifiers: Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), click(pos, true)]);
    render(vec![click(pos, false)]);
    render(vec![]);
    let action = visible_text(&render(vec![]), screen, "Move to").center();
    render(vec![Event::PointerMoved(action)]);
    render(vec![]);
    let nested = render(vec![]);
    let destination = visible_text(&nested, screen, "Workspace root").center();
    visible_text(&nested, screen, "Move to");
    render(vec![Event::PointerMoved(destination)]);
    let nested = render(vec![]);
    visible_text(&nested, screen, "Workspace root");
    visible_text(&nested, screen, "Move to");
}

#[test]
fn dropping_an_image_in_the_editor_persists_an_image_block() {
    verify_image_drop(true);
}

#[test]
fn native_image_drop_without_pointer_uses_the_last_editor_boundary() {
    verify_image_drop(false);
}

fn verify_image_drop(positioned: bool) {
    let _locale_guard = lock_visual_locale();
    #[derive(Debug)]
    struct FileDrop(std::path::PathBuf);
    impl egui::DroppedFile for FileDrop {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|error| error.to_string())
        }
    }

    let directory = common::temp_dir("image-block-drop");
    let workspace_path = directory.join("workspace.json");
    let image_path = directory.join("example.png");
    image::RgbaImage::from_pixel(12, 8, image::Rgba([40, 130, 220, 255]))
        .save(&image_path)
        .unwrap();
    let mut workspace = Workspace::seed("Image block workspace");
    workspace.settings.landing_page = Some("p-home".into());
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let server = WorkspaceServer::with_paths(
        workspace.clone(),
        workspace_path.clone(),
        directory.join("collab.json"),
    )
    .unwrap();
    let client = Client::new(DesktopApi::Local(Box::new(server)));
    let mut app = IonOfNotesApp::with_client(&cc, None, client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
    let mut time = 0.0;
    let hovering_file = std::cell::Cell::new(false);
    let hovered_image = image_path.clone();
    let mut render = |events, dropped_files| {
        time += 0.25;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                dropped_files,
                hovered_files: if hovering_file.get() {
                    vec![egui::HoveredFile {
                        path: Some(hovered_image.clone()),
                        ..Default::default()
                    }]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![], vec![]);
    let heading = visible_text(&render(vec![], vec![]), screen, "Overview");
    let drop_position = heading.center_top() - egui::vec2(0.0, 4.0);
    hovering_file.set(true);
    let hover = render(vec![Event::PointerMoved(drop_position)], vec![]);
    assert!(
        hover.shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::LineSegment { points, stroke }
            if points[0].y == points[1].y
                && (points[0].y - drop_position.y).abs() <= 24.0
                && points[1].x - points[0].x > 240.0 && stroke.width >= 2.0)
        }),
        "show the insertion boundary during file drag"
    );
    hovering_file.set(false);
    render(
        if positioned {
            vec![Event::PointerMoved(drop_position)]
        } else {
            vec![Event::PointerGone]
        },
        vec![std::sync::Arc::new(FileDrop(image_path))],
    );
    let saved = (0..200)
        .find_map(|_| {
            render(vec![], vec![]);
            let block = ion_of_notes::store::load(&workspace_path)
                .ok()
                .and_then(|workspace| {
                    workspace
                        .page("p-home")?
                        .blocks
                        .iter()
                        .find(|block| block.image.is_some())
                        .cloned()
                });
            if block.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            block
        })
        .expect("dropped image committed to the page");
    let image = saved.image.as_ref().unwrap();
    assert_eq!(saved.kind, ion_of_notes::model::BlockKind::Image);
    let prefix = "image-block-workspace-home-";
    assert!(
        image.asset.name.starts_with(prefix),
        "{}",
        image.asset.name
    );
    assert!(image.asset.name.ends_with(".webp"), "{}", image.asset.name);
    let date = &image.asset.name[prefix.len()..image.asset.name.len() - ".webp".len()];
    assert_eq!(date.len(), 8, "canonical date suffix: {}", image.asset.name);
    assert!(
        date.chars().all(|character| character.is_ascii_digit()),
        "canonical date suffix: {}",
        image.asset.name
    );
    assert_eq!(image.asset.mime, "image/webp");
    assert_eq!((image.asset.width, image.asset.height), (12, 8));
    assert_eq!(image.width_percent, 100);
    let workspace = ion_of_notes::store::load(&workspace_path).unwrap();
    let blocks = &workspace.page("p-home").unwrap().blocks;
    let inserted = blocks
        .iter()
        .position(|block| block.id == saved.id)
        .unwrap();
    assert_eq!(blocks[inserted + 1].text, "Overview");
    if !positioned {
        return;
    }
    let output = render(vec![], vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|clipped| {
            if let Shape::Mesh(mesh) = &clipped.shape
                && mesh.texture_id != egui::TextureId::default()
            {
                let visible = mesh.calc_bounds().intersect(clipped.clip_rect);
                return visible.is_positive().then_some(visible.center());
            }
            None
        })
        .expect("image renders using a texture");
    let button = |pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), button(true)], vec![]);
    render(vec![button(false)], vec![]);
    render(vec![], vec![]);
    let zoom = visible_text(&render(vec![], vec![]), screen, "Zoom in");
    assert!(
        zoom.top() > 36.0,
        "the viewer starts below the window controls"
    );
    let zoom_pos = zoom.center();
    let zoom_button = |pressed| Event::PointerButton {
        pos: zoom_pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    render(
        vec![Event::PointerMoved(zoom_pos), zoom_button(true)],
        vec![],
    );
    render(vec![zoom_button(false)], vec![]);
    visible_text(&render(vec![], vec![]), screen, "125%");
    render(
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        vec![],
    );
    let output = render(vec![], vec![]);
    assert!(
        output
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, "Zoom in").is_none())
    );
    let mut click_image_action = |label| {
        let output = render(vec![Event::PointerMoved(pos)], vec![]);
        let action = output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some(label))
            .expect("image toolbar action")
            .0;
        render(
            vec![Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: action,
                    data: None,
                },
            )],
            vec![],
        );
        render(vec![], vec![]);
        render(vec![], vec![])
    };
    let comments = click_image_action("Comment");
    visible_text(&comments, screen, "No comments yet.");
    let menu = click_image_action("More image actions");
    visible_text(&menu, screen, "Move to");
    let filtered = render(vec![Event::Text("delete".into())], vec![]);
    let delete = visible_text(&filtered, screen, "Delete").center();
    assert!(
        filtered
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, "Download PNG").is_none())
    );
    for pressed in [true, false] {
        render(
            vec![
                Event::PointerMoved(delete),
                Event::PointerButton {
                    pos: delete,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ],
            vec![],
        );
    }
    assert!(
        (0..200).any(|_| {
            render(vec![], vec![]);
            if ion_of_notes::store::load(&workspace_path)
                .is_ok_and(|workspace| workspace.block(&saved.id).is_none())
            {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            false
        }),
        "deleting the image from its own menu persists the removal"
    );
}

#[test]
fn dragging_over_empty_blocks_then_backspace_removes_the_selected_rows() {
    use ion_of_notes::model::{Block, BlockKind};

    let _locale_guard = lock_visual_locale();
    let mut workspace = Workspace::seed("Empty range");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().blocks = vec![
        Block::new("a", BlockKind::Paragraph, ""),
        Block::new("b", BlockKind::Paragraph, ""),
        Block::new("c", BlockKind::Paragraph, ""),
        Block::new("keep", BlockKind::Paragraph, "Unselected paragraph"),
    ];
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let placeholders = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .filter_map(|shape| text_rect(&shape.shape, "Press / to insert blocks"))
            .collect::<Vec<_>>()
    };
    render(vec![]);
    let places = placeholders(&render(vec![]));
    assert_eq!(places.len(), 3);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    let start = places[0].left_center() + Vec2::new(3.0, 0.0);
    let end = places[2].center();
    render(vec![Event::PointerMoved(start), press(start, true)]);
    render(vec![Event::PointerMoved(end)]);
    let selected = render(vec![press(end, false)]);
    let selection_fill = ctx.style_of(ctx.theme()).visuals.selection.bg_fill;
    let highlighted_rows = selected
        .shapes
        .iter()
        .filter(|shape| {
            matches!(
                &shape.shape,
                Shape::Rect(rect) if rect.fill == selection_fill && rect.rect.height() > 8.0
            )
        })
        .count();
    assert!(
        highlighted_rows >= places.len(),
        "covered empty rows show selection highlight"
    );
    render(vec![Event::Key {
        key: Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    let output = render(vec![]);
    assert!(placeholders(&output).is_empty());
    visible_text(&output, screen, "Unselected paragraph");
}

#[test]
fn focused_block_opens_its_action_menu_with_control_slash() {
    let _locale_guard = lock_visual_locale();
    let mut workspace = Workspace::seed("Block actions");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().blocks = vec![
        ion_of_notes::model::Block::new("empty", ion_of_notes::model::BlockKind::Paragraph, ""),
        ion_of_notes::model::Block::new(
            "heading",
            ion_of_notes::model::BlockKind::Heading1,
            "Overview",
        ),
        ion_of_notes::model::Block::new(
            "after",
            ion_of_notes::model::BlockKind::Paragraph,
            "After the heading",
        ),
    ];
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0));
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let pos = visible_text(&render(vec![]), screen, "Overview").center();
    let button = |pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), button(true)]);
    render(vec![button(false)]);
    assert!(
        ctx.memory(|memory| memory.focused()).is_some(),
        "clicking the block at {pos:?} should focus the editor"
    );
    render(shortcut(Key::Slash, false));
    render(vec![]);
    let output = render(vec![]);
    visible_text(&output, screen, "Duplicate");
    let color = visible_text(&output, screen, "Block color").center();
    render(vec![Event::PointerMoved(color)]);
    visible_text(&render(vec![]), screen, "Green text");
    let search = visible_text(&output, screen, "Search actions").center();
    render(vec![Event::PointerMoved(search)]);
    render(vec![
        Event::ModifiersChanged(Modifiers::NONE),
        Event::Text("green".into()),
    ]);
    let filtered = render(vec![]);
    visible_text(&filtered, screen, "Green background");
    assert!(
        filtered
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, "Duplicate").is_none())
    );
    render(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    let output = render(vec![]);
    let placeholder = ion_of_notes::i18n::t("block_placeholder");
    let empty = visible_text(&output, screen, &placeholder);
    let handle = egui::pos2(empty.left() - 16.0, empty.center().y);
    let target = visible_text(&output, screen, "After the heading").center() + egui::vec2(0.0, 7.0);
    let pointer = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(handle)]);
    render(vec![pointer(handle, true)]);
    render(vec![Event::PointerMoved(target)]);
    render(vec![]);
    render(vec![pointer(target, false)]);
    let output = render(vec![]);
    let empty = visible_text(&output, screen, &placeholder);
    assert!(empty.top() > visible_text(&output, screen, "After the heading").bottom());
    let handle = egui::pos2(empty.left() - 16.0, empty.center().y);
    render(vec![Event::PointerMoved(handle)]);
    render(vec![pointer(handle, true)]);
    render(vec![pointer(handle, false)]);
    render(vec![]);
    let delete = visible_text(&render(vec![]), screen, "Delete").center();
    render(vec![Event::PointerMoved(delete), pointer(delete, true)]);
    render(vec![pointer(delete, false)]);
    let output = render(vec![]);
    assert!(
        output
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, &placeholder).is_none())
    );
}

#[test]
fn document_link_hover_previews_local_content_and_external_address() {
    let _locale_guard = lock_visual_locale();
    use ion_of_notes::model::{Block, BlockKind, Page, RichText};
    let mut workspace = Workspace::seed("Preview fixture");
    workspace.settings.landing_page = Some("p-home".into());
    let mut target = Page::new("preview-target", "Preview target", "");
    target.blocks.push(Block::new(
        "excerpt",
        BlockKind::Callout,
        "Preview-only callout",
    ));
    workspace.add_page(target).unwrap();
    let mut external = Block::new("external", BlockKind::Paragraph, "External resource");
    external.rich_text = vec![RichText::with_link(
        "External resource",
        "https://example.invalid/reference",
    )];
    workspace.page_mut("p-home").unwrap().blocks = vec![
        Block::new("page-link", BlockKind::ChildPage, "preview-target"),
        external,
    ];
    let (ctx, screen) = (
        egui::Context::default(),
        Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1040.0, 740.0)),
    );
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    ion_of_notes::i18n::set_locale("en");
    let mut time = 0.0;
    let mut render = |events| {
        time += 0.2;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    let document = render(vec![]);
    let internal = document
        .shapes
        .iter()
        .filter_map(|shape| text_rect(&shape.shape, "Preview target"))
        .find(|rect| rect.left() > 300.0)
        .unwrap();
    let external = visible_text(&document, screen, "External resource");
    render(vec![Event::PointerMoved(internal.center())]);
    for _ in 0..4 {
        render(vec![]);
    }
    visible_text(&render(vec![]), screen, "Preview-only callout");
    render(vec![Event::PointerMoved(external.center())]);
    for _ in 0..4 {
        render(vec![]);
    }
    let output = render(vec![]);
    visible_text(&output, screen, "https://example.invalid/reference");
    assert!(
        output
            .shapes
            .iter()
            .all(|shape| text_rect(&shape.shape, "Preview-only callout").is_none())
    );
}

#[test]
fn sidebar_editor_menus_and_settings_are_visible_and_accessible_across_locales() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};

    for (locale, width, scale) in [
        ("en", 1024.0, 1.0),
        ("pt-BR", 1000.0, 1.5),
        ("eo", 1320.0, 1.25),
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut workspace = Workspace::seed("Visual matrix");
        workspace.settings.landing_page = Some("p-home".into());
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
        ion_of_notes::i18n::set_locale(locale);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 730.0));
        let mut render = |events| {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            output.textures_delta.clear();
            output
        };
        let click = |target_node| {
            Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node,
                data: None,
            })
        };
        render(vec![]);
        let page = render(vec![]);
        let sidebar_page = visible_text(&page, screen, "Projects");
        let editor_heading = visible_text(&page, screen, "Overview");
        assert!(sidebar_page.right() < editor_heading.left(), "{locale}");
        let more_label = ion_of_notes::i18n::t("more");
        let more = page
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some(&more_label))
            .expect("named page menu trigger")
            .0;
        render(vec![click(more)]);
        render(vec![]);
        let menu = render(vec![]);
        visible_text(&menu, screen, &ion_of_notes::i18n::t("copy_link"));
        render(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        render(shortcut(Key::Comma, false));
        render(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        let settings = render(vec![]);
        let preferences_label = ion_of_notes::i18n::t("preferences");
        let preferences = settings
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == Role::Tab && node.label() == Some(&preferences_label))
            .unwrap_or_else(|| panic!("{locale}: missing named Preferences tab"))
            .0;
        render(vec![click(preferences)]);
        let preferences_output = render(vec![]);
        visible_text(
            &preferences_output,
            screen,
            &ion_of_notes::i18n::ui_text("Appearance"),
        );
        assert!(
            preferences_output
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes
                .into_iter()
                .any(|(id, node)| id == preferences && node.is_selected().unwrap_or(false)),
            "{locale}"
        );
        let people_label = ion_of_notes::i18n::t("people");
        let people = render(vec![])
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == Role::Tab && node.label() == Some(&people_label))
            .unwrap_or_else(|| panic!("{locale}: missing named People tab"))
            .0;
        render(vec![click(people)]);
        let people_output = render(vec![]);
        visible_text(&people_output, screen, &ion_of_notes::i18n::ui_text("Role"));
        visible_text(
            &people_output,
            screen,
            &ion_of_notes::i18n::ui_text("Workspace owner"),
        );
    }
}

#[test]
fn notification_switches_expose_localized_accessible_labels() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};

    let desktop_alert = ion_of_notes::ui::rows_for("Notifications")
        .iter()
        .copied()
        .find(|row| row.id == "push_comments")
        .expect("desktop alert row");
    for locale in ["en", "pt-BR", "eo"] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut workspace = Workspace::seed("Localized switch fixture");
        workspace.settings.landing_page = Some("p-home".into());
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
        ion_of_notes::i18n::set_locale(locale);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1080.0, 760.0));
        let mut render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut app, ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        render(vec![]);
        render(shortcut(Key::Comma, false));
        render(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        let settings = render(vec![]);
        let notifications_label = ion_of_notes::i18n::ui_text("Notifications");
        let tab = settings
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| {
                node.role() == Role::Tab && node.label() == Some(notifications_label.as_str())
            })
            .unwrap_or_else(|| panic!("{locale}: missing localized Notifications tab"))
            .0;
        render(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: tab,
            data: None,
        })]);
        render(vec![]);
        let page = render(vec![]);
        let expected = ion_of_notes::i18n::ui_text(desktop_alert.title);
        let labels: Vec<String> = page
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .filter(|(_, node)| node.role() == Role::Switch)
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        assert!(
            labels.iter().any(|label| label == &expected),
            "{locale}: missing localized switch label {expected:?} in {labels:?}"
        );
    }
    ion_of_notes::i18n::set_locale("en");
}

#[test]
fn menu_resize_escape_focus_and_dialog_language_changes_stay_usable() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};

    ion_of_notes::i18n::set_locale("en");
    let mut workspace = Workspace::seed("Interaction matrix");
    workspace.settings.landing_page = Some("p-home".into());
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    let mut render = |events, screen: Rect| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let click = |target_node| {
        Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    let trigger = |output: &egui::FullOutput, name: &str| {
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some(name))
            .unwrap_or_else(|| panic!("missing {name}"))
            .0
    };

    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1024.0, 730.0));
    render(vec![], screen);
    let more_label = ion_of_notes::i18n::t("more");
    let more = trigger(&render(vec![], screen), &more_label);
    render(vec![click(more)], screen);
    render(vec![], screen);
    let open = render(vec![], screen);
    let copy_link = ion_of_notes::i18n::t("copy_link");
    let open_rect = visible_text(&open, screen, &copy_link);

    let smaller = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 620.0));
    let resized = render(vec![], smaller);
    let resized_rect = visible_text(&resized, smaller, &copy_link);
    assert!(smaller.contains_rect(open_rect));
    assert!(smaller.contains_rect(resized_rect));

    render(
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        smaller,
    );
    render(vec![], smaller);
    let closed = render(vec![], smaller);
    assert!(
        !closed
            .shapes
            .iter()
            .any(|shape| { text_rect(&shape.shape, &copy_link).is_some() })
    );
    let focus = closed.platform_output.accesskit_update.unwrap().focus;
    assert_eq!(focus, more, "Escape should restore trigger focus");

    render(shortcut(Key::Comma, false), smaller);
    render(vec![Event::ModifiersChanged(Modifiers::NONE)], smaller);
    render(vec![], smaller);
    let settings = render(vec![], smaller);
    let preferences = settings
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .find(|(_, node)| {
            node.role() == Role::Tab && node.label() == Some(&ion_of_notes::i18n::t("preferences"))
        })
        .expect("named preferences tab")
        .0;
    render(vec![click(preferences)], smaller);
    ion_of_notes::i18n::set_locale("pt-BR");
    let localized = render(vec![], smaller);
    visible_text(
        &localized,
        smaller,
        &ion_of_notes::i18n::ui_text("Appearance"),
    );
    ion_of_notes::i18n::set_locale("en");
}

#[test]
fn deep_sidebar_tree_stays_aligned_and_truncated_across_scale() {
    let _locale_guard = lock_visual_locale();
    use ion_of_notes::model::Page;

    ion_of_notes::i18n::set_locale("en");
    let mut workspace = Workspace::new("Deep tree matrix");
    for depth in 0..7 {
        let title = format!(
            "Deeply nested page level {depth} with a title long enough to require truncation"
        );
        let mut page = Page::new(format!("depth-{depth}"), title, "");
        if depth > 0 {
            page.parent = Some(format!("depth-{}", depth - 1));
        }
        workspace.add_page(page).unwrap();
    }
    workspace.settings.landing_page = Some("depth-0".into());
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0));
    let mut render = |events, scale: f32| {
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        output.textures_delta.clear();
        output
    };
    let click_at = |render: &mut dyn FnMut(Vec<Event>, f32) -> egui::FullOutput,
                    point: egui::Pos2,
                    scale: f32| {
        let button = |pressed| Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(point)], scale);
        render(vec![button(true)], scale);
        render(vec![button(false)], scale);
        render(vec![], scale)
    };
    let find_prefix = |output: &egui::FullOutput, prefix: &str| {
        output.shapes.iter().find_map(|shape| {
            shape_text_prefix(&shape.shape, prefix).map(|(_, rect)| (shape.clip_rect, rect))
        })
    };

    for _ in 0..20 {
        render(vec![], 1.0);
    }
    for depth in 0..5 {
        let output = render(vec![], 1.0);
        let (_, label) = find_prefix(&output, &format!("Deeply nested page level {depth}"))
            .unwrap_or_else(|| panic!("level {depth} not visible before expanding"));
        let point = egui::pos2(label.left() - 12.0, label.center().y);
        click_at(&mut render, point, 1.0);
    }
    let expanded = render(vec![], 1.0);
    let (clip, rect) = find_prefix(&expanded, "Deeply nested page level 5")
        .expect("level 5 appears after expanding its parent");
    assert!(rect.left() >= 0.0 && rect.right() <= 270.0);
    assert!(screen.expand(1.0).contains_rect(rect));
    assert!(clip.expand(1.0).contains_rect(rect));

    for _ in 0..4 {
        render(vec![], 1.5);
    }
    let scaled = render(vec![], 1.5);
    let (_, label) = find_prefix(&scaled, "Deeply nested page level 5")
        .expect("level 5 remains visible at increased scale");
    click_at(
        &mut render,
        egui::pos2(label.left() - 12.0, label.center().y),
        1.5,
    );
    let final_frame = render(vec![], 1.5);
    let (scaled_clip, scaled_label) = find_prefix(&final_frame, "Deeply nested page level 6")
        .expect("deepest page remains reachable at increased scale");
    assert!(scaled_label.left() >= 0.0 && scaled_label.right() <= 270.0);
    assert!(screen.expand(1.0).contains_rect(scaled_label));
    assert!(scaled_clip.width() > 0.0 && scaled_clip.intersects(scaled_label));
}

fn shape_text_prefix<'a>(shape: &'a Shape, prefix: &str) -> Option<(&'a str, Rect)> {
    match shape {
        Shape::Vec(children) => children
            .iter()
            .find_map(|shape| shape_text_prefix(shape, prefix)),
        Shape::Text(text) if text.galley.text().starts_with(prefix) => Some((
            text.galley.text(),
            text.galley.mesh_bounds.translate(text.pos.to_vec2()),
        )),
        _ => None,
    }
}

#[test]
fn save_failure_keeps_document_content_and_retry_accessible() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::Role;
    use ion_of_notes::store::WorkspaceStore;
    use std::time::{Duration, Instant};

    struct FailingStore;

    impl WorkspaceStore for FailingStore {
        fn persist(&self, _: &Workspace) -> std::io::Result<()> {
            Err(std::io::Error::other("simulated save failure"))
        }
    }

    ion_of_notes::i18n::set_locale("en");
    let mut workspace = Workspace::seed("Save failure matrix");
    workspace.settings.id = "visual-matrix-save-failure".into();
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Editable document".into();
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_store(
        workspace.clone(),
        FailingStore,
    ))));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = IonOfNotesApp::with_client(&cc, None, client, workspace);
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0));
    let clock = std::cell::Cell::new(0.0);
    let mut render = |events| {
        clock.set(clock.get() + 0.5);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                time: Some(clock.get()),
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let initial = render(vec![]);
    let title = initial
        .shapes
        .iter()
        .filter_map(|shape| {
            text_rect(&shape.shape, "Editable document")
                .filter(|rect| rect.left() > 300.0 && rect.height() > 20.0)
        })
        .max_by(|left, right| left.height().total_cmp(&right.height()))
        .expect("page title in editor");
    let point = title.center();
    for pressed in [true, false] {
        render(vec![
            Event::PointerMoved(point),
            Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    render(vec![
        Event::ModifiersChanged(Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        }),
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                ctrl: true,
                command: true,
                ..Modifiers::NONE
            },
        },
        Event::Text("Editable document failed save".into()),
    ]);
    render(vec![Event::ModifiersChanged(Modifiers::NONE)]);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut failed = render(vec![]);
    loop {
        let found = failed.shapes.iter().any(|shape| {
            text_rect(&shape.shape, "Local changes could not be saved.").is_some_and(|text| {
                screen.contains_rect(text) && shape.clip_rect.contains_rect(text)
            })
        });
        if found {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "save failure status did not appear"
        );
        failed = render(vec![]);
        std::thread::yield_now();
    }
    assert!(
        visible_text(&failed, screen, "Local changes could not be saved.").top()
            > screen.center().y
    );
    visible_text(&failed, screen, "Editable document failed save");
    visible_text(&failed, screen, "Projects");
    let nodes = failed.platform_output.accesskit_update.unwrap().nodes;
    assert!(
        nodes.iter().any(|(_, node)| {
            node.role() == Role::Button
                && node.label() == Some(&ion_of_notes::i18n::ui_text("Retry save"))
        }),
        "failed save must keep the retry action accessible"
    );
}

#[cfg(debug_assertions)]
#[test]
fn development_gallery_uses_accessible_actions_and_dialogs() {
    let _locale_guard = lock_visual_locale();
    use egui::accesskit::{Action, ActionRequest, TreeId};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let workspace = Workspace::seed("Gallery fixture");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = IonOfNotesApp::with_client(&cc, Some(Default::default()), client, workspace);
    app.show_component_gallery();
    let mut render = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1000.0, 760.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut app, ui, &mut frame),
        );
        output.textures_delta.clear();
        output
    };
    let label = |output: egui::FullOutput, name: &str| {
        output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some(name))
            .unwrap_or_else(|| panic!("missing gallery action {name}"))
    };
    let click = |target_node| {
        Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    let (open, _) = label(render(vec![]), "Open sample dialog");
    let (_, disabled) = label(render(vec![]), "Disabled action");
    assert!(disabled.is_disabled());
    render(vec![click(open)]);
    let (close, _) = label(render(vec![]), "Close sample dialog");
    render(vec![click(close)]);
    let next = render(vec![]);
    assert!(
        !next
            .shapes
            .iter()
            .any(|shape| text_rect(&shape.shape, "Sample dialog").is_some())
    );
}

#[test]
fn server_settings_render_localized_labels_and_accessible_fields() {
    let _locale_guard = lock_visual_locale();
    for locale in ["en", "pt-BR", "eo"] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let workspace = Workspace::seed("Server settings locale");
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut app = IonOfNotesApp::with_client(&cc, None, client, workspace);
        ion_of_notes::i18n::set_locale(locale);
        app.open_server_login("http://127.0.0.1:8787".into());
        let mut render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1120.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut app, ui, &mut frame),
            );
            output.textures_delta.clear();
            output
        };
        for _ in 0..2 {
            render(vec![]);
        }
        let output = render(vec![]);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1120.0, 760.0));
        for expected in [
            "Self-hosted server",
            "Connect to a running --serve instance. The password is sent only to that server and is not stored.",
            "Server URL",
            "Email",
            "Password",
            "Create an account for an invited email",
            "Connect",
        ] {
            visible_text(&output, screen, &ion_of_notes::i18n::ui_text(expected));
        }
    }
    ion_of_notes::i18n::set_locale("en");
}
