//! Layout regressions through the production frame, without a native display.

use egui::{Event, Key, Modifiers, Rect, Shape, Vec2};
use ion_of_notes::app::DesktopApi;
use ion_of_notes::client::Client;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::ui::NotionApp;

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
