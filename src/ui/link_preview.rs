//! Hover previews from the current workspace. External addresses are display text.

use super::{
    block_selection::RichRun,
    icons::draw_page_icon,
    palette::{Palette, text_color},
    widgets::popover_frame,
};
use crate::model::{BlockKind, Page, PageFont, Workspace};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Vec2};

#[derive(Clone, PartialEq, Eq)]
enum Target {
    Page(String),
    Address(String),
}

#[derive(Clone)]
struct Hover {
    target: Target,
    anchor: Pos2,
}

fn preview_id() -> egui::Id {
    egui::Id::unique("document_link_preview")
}

fn request(ctx: &egui::Context, target: Target, rect: Rect) {
    ctx.data_mut(|data| {
        data.insert_temp(
            preview_id().with("request"),
            Some(Hover {
                target,
                anchor: rect.left_bottom(),
            }),
        )
    });
}

pub(super) fn request_page(ctx: &egui::Context, page: &str, rect: Rect) {
    request(ctx, Target::Page(page.into()), rect);
}

pub(super) fn request_inline(
    ctx: &egui::Context,
    output: &egui::text_edit::TextEditOutput,
    runs: &[RichRun],
    pointer: Pos2,
) {
    let offset = pointer - output.galley_pos;
    let cursor = output.galley.cursor_from_pos(offset);
    let caret = output.galley.pos_from_cursor(cursor);
    if !caret.y_range().contains(offset.y) || (caret.left() - offset.x).abs() > 10.0 {
        return;
    }
    let mut start = 0;
    for run in runs {
        let end = start + run.text.chars().count();
        if cursor.index.0 < end {
            if let Some(url) = &run.link {
                let anchor = caret.translate(output.galley_pos.to_vec2());
                if let Some(page) = url.strip_prefix("ion-of-notes://page/") {
                    request_page(ctx, page, anchor);
                } else if url.starts_with("https://") || url.starts_with("http://") {
                    let address = url
                        .chars()
                        .filter(|character| !character.is_control())
                        .take(512)
                        .collect();
                    request(ctx, Target::Address(address), anchor);
                }
            }
            break;
        }
        start = end;
    }
}

pub(super) fn render(ctx: &egui::Context, workspace: &Workspace, palette: &Palette, enabled: bool) {
    let id = preview_id();
    let hover = ctx.data_mut(|data| {
        data.remove_temp::<Option<Hover>>(id.with("request"))
            .flatten()
    });
    let Some(hover) = hover.filter(|_| enabled) else {
        ctx.data_mut(|data| data.remove::<(Target, f64)>(id));
        return;
    };
    let now = ctx.input(|input| input.time);
    let elapsed = ctx.data_mut(|data| {
        if let Some((target, since)) = data.get_temp::<(Target, f64)>(id)
            && target == hover.target
        {
            now - since
        } else {
            data.insert_temp(id, (hover.target.clone(), now));
            0.0
        }
    });
    const DELAY: f64 = 0.3;
    if elapsed < DELAY {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(DELAY - elapsed));
        return;
    }
    egui::Area::new(id.with("tooltip"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(hover.anchor + egui::vec2(0.0, 6.0))
        .show(ctx, |ui| match hover.target {
            Target::Page(page) => {
                if let Some(page) = workspace
                    .page(&page)
                    .filter(|page| !page.trashed && !page.archived)
                {
                    popover_frame(palette).show(ui, |ui| render_page(ui, page, palette));
                }
            }
            Target::Address(address) => {
                popover_frame(palette).show(ui, |ui| {
                    ui.set_max_width(260.0);
                    ui.add(egui::Label::new(address).wrap());
                });
            }
        });
}

fn render_page(ui: &mut egui::Ui, page: &Page, palette: &Palette) {
    ui.set_width(246.0);
    if !page.icon.is_empty() {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        draw_page_icon(ui.painter(), rect, &page.icon, palette, false);
    }
    ui.strong(&page.title);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 86.0), Sense::hover());
    let mut excerpt = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    excerpt.set_clip_rect(rect.intersect(ui.clip_rect()));
    for block in page
        .blocks
        .iter()
        .filter(|block| {
            !block.in_trash && !block.text.trim().is_empty() && !block.kind.is_child_page()
        })
        .take(3)
    {
        let family = match page.appearance.font {
            PageFont::Default => FontFamily::Proportional,
            PageFont::Serif => FontFamily::Name("Serif".into()),
            PageFont::Mono => FontFamily::Monospace,
        };
        let size = if block.kind.is_heading() {
            15.0
        } else if page.appearance.small_text {
            10.0
        } else {
            12.0
        };
        let mut text = RichText::new(block.text.chars().take(220).collect::<String>())
            .font(FontId::new(size, family));
        if block.kind.is_heading() {
            text = text.strong();
        }
        if let Some(color) = &block.colors.foreground {
            text = text.color(text_color(color, palette.dark));
        }
        let fill = block
            .colors
            .background
            .as_deref()
            .map(|name| text_color(name, palette.dark).gamma_multiply(0.21))
            .or_else(|| {
                matches!(
                    block.kind,
                    BlockKind::Callout | BlockKind::Quote | BlockKind::Code
                )
                .then_some(palette.hover)
            });
        if let Some(fill) = fill {
            egui::Frame::NONE
                .fill(fill)
                .corner_radius(4)
                .inner_margin(6)
                .show(&mut excerpt, |ui| ui.label(text));
        } else {
            excerpt.label(text);
        }
    }
    let top = rect.bottom() - 22.0;
    let mut fade = egui::Mesh::default();
    fade.colored_vertex(egui::pos2(rect.left(), top), Color32::TRANSPARENT);
    fade.colored_vertex(egui::pos2(rect.right(), top), Color32::TRANSPARENT);
    fade.colored_vertex(rect.right_bottom(), palette.content);
    fade.colored_vertex(rect.left_bottom(), palette.content);
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(fade));
}
