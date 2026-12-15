use crate::model::{CoverDesign, CoverGradient, Page};
use crate::ui::{commands::Command, palette::Palette, widgets};
use egui::{Color32, Painter, Rect, Sense, Vec2};

use super::{CoverAction, CoverSource, GALLERY};

#[derive(Clone)]
struct Picker {
    tab: &'static str,
    link: String,
    gradient: CoverGradient,
}

pub(super) fn picker(
    anchor: &egui::Response,
    page: &Page,
    workspace_id: &str,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let key = anchor.id.with("cover_picker");
    egui::Popup::menu(anchor)
        .align(egui::RectAlign::BOTTOM_END)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(widgets::popover_frame(palette))
        .show(|ui| {
            ui.set_width((ui.ctx().content_rect().width() - 28.0).clamp(260.0, 420.0));
            let mut picker = ui
                .ctx()
                .data(|data| data.get_temp::<Picker>(key))
                .unwrap_or_else(|| Picker {
                    tab: "Gallery",
                    link: String::new(),
                    gradient: match page.cover_design {
                        Some(CoverDesign::Gradient(gradient)) => gradient,
                        _ => GALLERY[0].1,
                    },
                });
            ui.horizontal_wrapped(|ui| {
                for tab in ["Gallery", "Upload", "Link"] {
                    if widgets::tab_button(ui, tab, picker.tab == tab, None, palette).clicked() {
                        picker.tab = tab;
                    }
                }
                if widgets::tab_button(ui, "Remove cover", false, None, palette).clicked() {
                    commands.push(Command::PageCover(CoverAction::Change(
                        page.id.clone(),
                        None,
                    )));
                    ui.close();
                }
            });
            ui.separator();
            let mut source = None;
            match picker.tab {
                "Gallery" => gallery(ui, page, &mut picker.gradient, palette, commands),
                "Upload" => {
                    if widgets::tab_button(ui, "Choose image", true, None, palette).clicked() {
                        source = Some(CoverSource::File);
                    }
                    if widgets::tab_button(ui, "Paste image", false, None, palette).clicked()
                        || ui.input(|input| {
                            input
                                .events
                                .iter()
                                .any(|event| matches!(event, egui::Event::Paste(_)))
                        })
                    {
                        source = Some(CoverSource::Clipboard);
                    }
                }
                "Link" => {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut picker.link)
                            .desired_width(f32::INFINITY)
                            .hint_text("https://example.com/cover.png"),
                    );
                    if !picker.link.trim().is_empty()
                        && (widgets::tab_button(ui, "Apply link", true, None, palette).clicked()
                            || (field.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter))))
                    {
                        source = Some(CoverSource::Link(picker.link.trim().to_owned()));
                    }
                }
                _ => {}
            }
            if let Some(source) = source {
                commands.push(Command::PageCover(CoverAction::Load(
                    page.id.clone(),
                    source,
                )));
            }
            if let Some(message) = super::actions::load_status(ui.ctx(), workspace_id, &page.id) {
                ui.label(egui::RichText::new(message).color(palette.muted));
            }
            ui.ctx().data_mut(|data| data.insert_temp(key, picker));
        });
}

fn gallery(
    ui: &mut egui::Ui,
    page: &Page,
    custom: &mut CoverGradient,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let tile_width = ((ui.available_width() - 28.0) / 4.0).max(48.0);
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for (name, gradient) in GALLERY {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(tile_width, 46.0), Sense::click());
            paint_gradient(ui.painter(), rect.shrink(2.0), gradient);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), name)
            });
            if response.on_hover_text(name).clicked() {
                chosen = Some(gradient);
            }
        }
    });
    ui.separator();
    ui.collapsing("Custom gradient", |ui| {
        ui.horizontal(|ui| {
            ui.label("Start");
            ui.color_edit_button_srgb(&mut custom.start);
            ui.label("End");
            ui.color_edit_button_srgb(&mut custom.end);
        });
        ui.add(egui::Slider::new(&mut custom.angle, 0..=359).text("Angle"));
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
        paint_gradient(ui.painter(), rect, *custom);
        if widgets::tab_button(ui, "Apply gradient", true, None, palette).clicked() {
            chosen = Some(*custom);
        }
    });
    if let Some(gradient) = chosen {
        commands.push(Command::PageCover(CoverAction::Change(
            page.id.clone(),
            Some(CoverDesign::Gradient(gradient)),
        )));
        ui.close();
    }
}

pub(super) fn paint_gradient(painter: &Painter, rect: Rect, gradient: CoverGradient) {
    // A small mesh samples the same gradient used when downloading a PNG.
    const STEPS: u32 = 12;
    let sample = gradient_sampler(gradient);
    let mut mesh = egui::Mesh::default();
    for y in 0..=STEPS {
        for x in 0..=STEPS {
            let x = x as f32 / STEPS as f32;
            let y = y as f32 / STEPS as f32;
            let [r, g, b] = sample(x, y);
            mesh.colored_vertex(
                rect.min + rect.size() * egui::vec2(x, y),
                Color32::from_rgb(r, g, b),
            );
        }
    }
    for y in 0..STEPS {
        for x in 0..STEPS {
            let top = y * (STEPS + 1) + x;
            let bottom = top + STEPS + 1;
            mesh.add_triangle(top, bottom, top + 1);
            mesh.add_triangle(top + 1, bottom, bottom + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn gradient_sampler(gradient: CoverGradient) -> impl Fn(f32, f32) -> [u8; 3] {
    let (dy, dx) = f32::from(gradient.angle).to_radians().sin_cos();
    let span = dx.abs() + dy.abs();
    move |x, y| {
        let factor = (0.5 + ((x - 0.5) * dx + (y - 0.5) * dy) / span).clamp(0.0, 1.0);
        std::array::from_fn(|channel| {
            let start = f32::from(gradient.start[channel]);
            let end = f32::from(gradient.end[channel]);
            (start + (end - start) * factor).round() as u8
        })
    }
}
