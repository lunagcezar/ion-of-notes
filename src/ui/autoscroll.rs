//! Middle-button autoscroll for native overflow surfaces.

use egui::scroll_area::{ScrollAreaOutput, ScrollBarVisibility};
use egui::{Context, Id, LayerId, PointerButton, Pos2, Rect, ScrollArea as Native, Ui, Vec2};
use std::{ops::Range, time::Duration};

#[derive(Clone, Copy)]
struct Region {
    id: Id,
    native_id: Id,
    layer: LayerId,
    rect: Rect,
    max: Vec2,
}

#[derive(Clone, Copy)]
struct Capture {
    region: Region,
    origin: Pos2,
}

fn regions() -> Id {
    Id::unique("autoscroll_regions")
}
fn capture() -> Id {
    Id::unique("autoscroll_capture")
}

pub(super) fn begin(ctx: &Context) {
    let active = ctx.data_mut(|data| {
        data.insert_temp(regions(), Vec::<Region>::new());
        data.get_temp::<Capture>(capture())
    });
    if active.is_some() {
        let stop = ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                || !input.focused
                || (input.pointer.any_pressed()
                    && !input.pointer.button_pressed(PointerButton::Middle))
                || input.pointer.hover_pos().is_none()
        });
        if stop {
            ctx.data_mut(|data| data.remove::<Capture>(capture()));
        }
    }
}

pub(super) fn finish(ctx: &Context) {
    let (active, regions) = ctx.data(|data| {
        (
            data.get_temp::<Capture>(capture()),
            data.get_temp::<Vec<Region>>(regions()).unwrap_or_default(),
        )
    });
    let middle = ctx.input(|input| {
        input
            .pointer
            .button_pressed(PointerButton::Middle)
            .then(|| input.pointer.interact_pos())
            .flatten()
    });
    // Nested surfaces register before their parents, even if both rects coincide.
    let active = if let Some(origin) = middle {
        let layer = ctx.layer_id_at(origin);
        regions
            .iter()
            .find(|region| Some(region.layer) == layer && region.rect.contains(origin))
            .map(|region| Capture {
                region: *region,
                origin,
            })
            .filter(|_| active.is_none())
    } else {
        active.and_then(|active| {
            regions
                .iter()
                .find(|region| region.id == active.region.id)
                .map(|region| Capture {
                    region: *region,
                    ..active
                })
        })
    };
    ctx.data_mut(|data| {
        if let Some(active) = active {
            data.insert_temp(capture(), active);
        } else {
            data.remove::<Capture>(capture());
        }
    });
    if let Some(active) = active {
        let painter = ctx.layer_painter(LayerId::new(egui::Order::Tooltip, capture()));
        let color = ctx.global_style().visuals.text_color();
        painter.circle_stroke(active.origin, 9.0, egui::Stroke::new(1.0, color));
        painter.circle_filled(active.origin, 2.0, color);
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn offset(ui: &Ui, id: Id) -> Option<Vec2> {
    let active = ui
        .data(|data| data.get_temp::<Capture>(capture()))
        .filter(|active| active.region.id == id && active.region.layer == ui.layer_id())?;
    let (pointer, seconds) =
        ui.input(|input| (input.pointer.hover_pos(), input.stable_dt.min(0.05)));
    let delta = pointer? - active.origin;
    let speed =
        |distance: f32| ((distance.abs() - 9.0).max(0.0) * 11.0).min(1600.0) * distance.signum();
    let current =
        egui::scroll_area::State::load(ui.ctx(), active.region.native_id)?.clamped_offset();
    Some(
        (current + Vec2::new(speed(delta.x), speed(delta.y)) * seconds)
            .clamp(Vec2::ZERO, active.region.max),
    )
}

/// Preserve egui's normal scrollbar, wheel, and virtualization behavior.
pub(in crate::ui) struct ScrollArea {
    native: Native,
    horizontal: bool,
}

impl ScrollArea {
    pub fn vertical() -> Self {
        Self {
            native: Native::vertical(),
            horizontal: false,
        }
    }
    pub fn horizontal() -> Self {
        Self {
            native: Native::horizontal(),
            horizontal: true,
        }
    }

    pub fn max_width(mut self, value: f32) -> Self {
        self.native = self.native.max_width(value);
        self
    }

    pub fn max_height(mut self, value: f32) -> Self {
        self.native = self.native.max_height(value);
        self
    }

    pub fn id_salt(mut self, value: impl egui::AsIdSalt) -> Self {
        self.native = self.native.id_salt(value);
        self
    }

    pub fn auto_shrink(mut self, value: [bool; 2]) -> Self {
        self.native = self.native.auto_shrink(value);
        self
    }

    pub fn scroll_bar_visibility(mut self, value: ScrollBarVisibility) -> Self {
        self.native = self.native.scroll_bar_visibility(value);
        self
    }

    pub fn vertical_scroll_offset(mut self, value: f32) -> Self {
        self.native = self.native.vertical_scroll_offset(value);
        self
    }

    pub fn show<R>(self, ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
        self.draw(ui, |native, ui| native.show(ui, contents))
    }

    pub fn show_rows<R>(
        self,
        ui: &mut Ui,
        height: f32,
        rows: usize,
        contents: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> ScrollAreaOutput<R> {
        self.draw(ui, |native, ui| {
            native.show_rows(ui, height, rows, contents)
        })
    }

    fn draw<R>(
        self,
        ui: &mut Ui,
        render: impl FnOnce(Native, &mut Ui) -> ScrollAreaOutput<R>,
    ) -> ScrollAreaOutput<R> {
        let id = ui.next_auto_id().with("autoscroll");
        let native = if let Some(offset) = offset(ui, id) {
            self.native.scroll_offset(offset)
        } else {
            self.native
        };
        let output = render(native, ui);
        let overflow = (output.content_size - output.inner_rect.size()).max(Vec2::ZERO);
        let max = if self.horizontal {
            Vec2::new(overflow.x, 0.0)
        } else {
            Vec2::new(0.0, overflow.y)
        };
        let rect = ui.clip_rect().intersect(output.inner_rect);
        if ui.is_enabled() && !ui.is_sizing_pass() && rect.is_positive() && max.max_elem() > 1.0 {
            ui.data_mut(|data| {
                data.get_temp_mut_or_default::<Vec<Region>>(regions())
                    .push(Region {
                        id,
                        native_id: output.id,
                        layer: ui.layer_id(),
                        rect,
                        max,
                    });
            });
        }
        output
    }
}
