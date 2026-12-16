//! Layout regressions through the production frame, without a native display.

use egui::{Event, Key, Modifiers, Rect, Shape, Vec2};
use ion_of_notes::app::DesktopApi;
use ion_of_notes::client::Client;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::ui::NotionApp;

// Each scenario changes the process-wide translation locale.
static VISUAL_LOCALE: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
fn desktop_header_layout_survives_theme_locale_and_scale_changes() {
    let _locale_guard = VISUAL_LOCALE.lock().unwrap();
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
        let mut app = NotionApp::with_client(&cc, Some(Default::default()), client, workspace);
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
fn sidebar_editor_menus_and_settings_are_visible_and_accessible_across_locales() {
    let _locale_guard = VISUAL_LOCALE.lock().unwrap();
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
        let mut app = NotionApp::with_client(&cc, Some(Default::default()), client, workspace);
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
    }
}

#[cfg(debug_assertions)]
#[test]
fn development_gallery_uses_accessible_actions_and_dialogs() {
    let _locale_guard = VISUAL_LOCALE.lock().unwrap();
    use egui::accesskit::{Action, ActionRequest, TreeId};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let workspace = Workspace::seed("Gallery fixture");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let mut app = NotionApp::with_client(&cc, Some(Default::default()), client, workspace);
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
