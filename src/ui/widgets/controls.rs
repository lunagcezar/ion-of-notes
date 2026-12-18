//! Shared action buttons, icon buttons and menu rows.

use crate::ui::constants::{
    FONT_CAPTION, FONT_ROW, MENU_ROW_HEIGHT, MENU_ROW_RADIUS, MENU_TEXT_SIZE, ROW_RADIUS, SPACE_8,
    SPACE_10, SPACE_16, SPACE_40, STROKE_HAIRLINE,
};
use crate::ui::palette::Palette;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

pub(in crate::ui) fn paint_control_state(
    ui: &egui::Ui,
    response: &egui::Response,
    radius: u8,
    palette: &Palette,
) {
    if !response.enabled() {
        return;
    }
    let radius = CornerRadius::same(radius);
    if response.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(response.rect, radius, palette.selected);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(response.rect, radius, palette.hover);
    }
    paint_focus_outline(ui, response, radius, palette);
}

pub(in crate::ui) fn paint_focus_outline(
    ui: &egui::Ui,
    response: &egui::Response,
    radius: CornerRadius,
    palette: &Palette,
) {
    if response.enabled() && response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            radius,
            Stroke::new(STROKE_HAIRLINE, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
}

pub(in crate::ui) fn navigation_hint(response: egui::Response, label: &str) -> egui::Response {
    super::name_navigation_row(&response, label);
    if response.has_focus() && !response.hovered() {
        egui::Tooltip::for_widget(&response).show(|ui| ui.label(label));
        response
    } else {
        response.on_hover_text(label)
    }
}

pub(in crate::ui) fn glyph_button(
    ui: &mut egui::Ui,
    size: Vec2,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    paint_control_state(ui, &response, ROW_RADIUS, palette);
    let color = if response.enabled() && (response.hovered() || response.has_focus()) {
        palette.text
    } else {
        palette.muted
    };
    draw(ui.painter(), rect, color);
    response
}

pub(in crate::ui) fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    glyph_button(ui, Vec2::splat(size), palette, draw)
}

pub(in crate::ui) fn labeled_icon_button(
    ui: &mut egui::Ui,
    size: f32,
    label: &str,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let response = icon_button(ui, size, palette, draw);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    response.on_hover_text(label)
}

/// A clickable row with a label and an optional shortcut hint.
pub(in crate::ui) fn menu_button(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_HEIGHT),
        Sense::click(),
    );
    paint_control_state(ui, &response, MENU_ROW_RADIUS, palette);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    let color = if response.enabled() {
        palette.text
    } else {
        palette.muted
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        FontId::proportional(MENU_TEXT_SIZE),
        color,
    );
    let reserve = if hint.is_empty() { SPACE_10 } else { SPACE_40 };
    job.wrap.max_width = (rect.width() - SPACE_10 - reserve).max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        Pos2::new(
            rect.left() + SPACE_10,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    if !hint.is_empty() {
        ui.painter().text(
            rect.max + Vec2::new(-SPACE_8, -MENU_ROW_HEIGHT / 2.0),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(FONT_CAPTION),
            palette.muted,
        );
    }
    response
}

/// Button sizes and emphasis for content panels and inline toolbars.
#[derive(Clone, Copy)]
pub(in crate::ui) enum ButtonStyle {
    Tab(bool),
    AnimatedTab { selected: bool, label_fraction: f32 },
    Small,
    Danger,
    Primary,
    Dropdown(Option<f32>),
}

pub(in crate::ui) fn tab_button(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<egui_material_icons::MaterialIcon>,
    palette: &Palette,
) -> egui::Response {
    tab_button_with_detail(ui, label, selected, icon, None, palette)
}

pub(in crate::ui) fn tab_button_with_detail(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<egui_material_icons::MaterialIcon>,
    detail: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    button_with_detail(ui, label, ButtonStyle::Tab(selected), icon, detail, palette)
}

/// Keep the icon fixed as the space available to the label expands.
pub(in crate::ui) fn animated_icon_tab(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: egui_material_icons::MaterialIcon,
    label_fraction: f32,
    palette: &Palette,
) -> egui::Response {
    action_button(
        ui,
        label,
        ButtonStyle::AnimatedTab {
            selected,
            label_fraction,
        },
        Some(icon),
        palette,
    )
}

/// Keep one gap between adjacent tabs and between wrapped rows of tabs.
pub(in crate::ui) fn tab_strip<R>(ui: &mut egui::Ui, tabs: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(crate::ui::constants::TAB_BUTTON_GAP);
        ui.spacing_mut().interact_size.y = crate::ui::constants::TAB_BUTTON_HEIGHT;
        ui.horizontal_wrapped(tabs).inner
    })
    .inner
}

/// Lay out action buttons in a row with one shared gap and height.
pub(in crate::ui) fn button_group_row<R>(
    ui: &mut egui::Ui,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(crate::ui::constants::BUTTON_GROUP_GAP);
        ui.spacing_mut().interact_size.y = crate::ui::constants::BUTTON_GROUP_HEIGHT;
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), contents)
            .inner
    })
    .inner
}

/// Lay out action buttons in a column with one shared gap and height.
pub(in crate::ui) fn button_group_column<R>(
    ui: &mut egui::Ui,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(crate::ui::constants::BUTTON_GROUP_GAP);
        ui.spacing_mut().interact_size.y = crate::ui::constants::BUTTON_GROUP_HEIGHT;
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), contents)
            .inner
    })
    .inner
}

/// Share native button interaction, padding and a visually centered glyph.
pub(in crate::ui) fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    style: ButtonStyle,
    icon: Option<egui_material_icons::MaterialIcon>,
    palette: &Palette,
) -> egui::Response {
    button_with_detail(ui, label, style, icon, None, palette)
}

fn button_with_detail(
    ui: &mut egui::Ui,
    label: &str,
    style: ButtonStyle,
    icon: Option<egui_material_icons::MaterialIcon>,
    detail: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    use crate::ui::constants::{
        ACTION_BUTTON_RADIUS, BUTTON_CONTENT_GAP, SMALL_BUTTON_HEIGHT, SMALL_BUTTON_ICON,
        SMALL_BUTTON_PAD_X, SMALL_BUTTON_PAD_Y, TAB_BUTTON_HEIGHT, TAB_BUTTON_PAD_X,
        TAB_BUTTON_PAD_Y,
    };
    let compact = matches!(style, ButtonStyle::Small | ButtonStyle::Danger);
    let primary = matches!(style, ButtonStyle::Primary);
    let selected = matches!(
        style,
        ButtonStyle::Tab(true) | ButtonStyle::AnimatedTab { selected: true, .. }
    );
    let base_height = if compact {
        SMALL_BUTTON_HEIGHT
    } else {
        TAB_BUTTON_HEIGHT
    };
    let group_height = ui.spacing().interact_size.y;
    let height = if group_height >= SMALL_BUTTON_HEIGHT {
        base_height.max(group_height)
    } else {
        base_height
    };
    let (height, padding, size, font_size) = if compact {
        (
            height,
            Vec2::new(SMALL_BUTTON_PAD_X, SMALL_BUTTON_PAD_Y),
            SMALL_BUTTON_ICON,
            FONT_CAPTION,
        )
    } else {
        (
            height,
            Vec2::new(TAB_BUTTON_PAD_X, TAB_BUTTON_PAD_Y),
            SPACE_16,
            FONT_ROW,
        )
    };
    let color = if primary {
        Color32::WHITE
    } else if matches!(style, ButtonStyle::Danger) {
        palette.danger
    } else if selected || matches!(style, ButtonStyle::Dropdown(_)) {
        palette.text
    } else {
        palette.muted
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = padding;
        let text = egui::RichText::new(label).size(font_size).color(color);
        let mut atoms = egui::Atoms::new(());
        let glyph = |icon| {
            egui::Atom::from(egui::AtomKind::closure(move |_ui, _args| {
                egui::IntoSizedResult {
                    intrinsic_size: Vec2::splat(size),
                    sized: egui::SizedAtomKind::Paint {
                        size: Vec2::splat(size),
                        paint: std::sync::Arc::new(move |ui, args| {
                            crate::ui::icons::draw_material_icon_at_size(
                                ui.painter(),
                                args.rect,
                                icon,
                                color,
                                size,
                            );
                        }),
                    },
                }
            }))
        };
        if let Some(icon) = icon {
            atoms.push_right(glyph(icon));
        }
        if let ButtonStyle::AnimatedTab { label_fraction, .. } = style {
            if label_fraction > 0.0 {
                let galley = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    FontId::proportional(font_size),
                    color,
                );
                let intrinsic_size = Vec2::new(
                    ((galley.size().x + BUTTON_CONTENT_GAP) * label_fraction - BUTTON_CONTENT_GAP)
                        .max(0.0),
                    galley.size().y,
                );
                if intrinsic_size.x > 0.0 {
                    atoms.push_right(egui::Atom::from(egui::AtomKind::closure(
                        move |_ui, _args| {
                            let galley = galley.clone();
                            egui::IntoSizedResult {
                                intrinsic_size,
                                sized: egui::SizedAtomKind::Paint {
                                    size: intrinsic_size,
                                    paint: std::sync::Arc::new(move |ui, args| {
                                        ui.painter().with_clip_rect(args.rect).galley(
                                            args.rect.min,
                                            galley.clone(),
                                            color,
                                        );
                                    }),
                                },
                            }
                        },
                    )));
                }
            }
        } else if !label.is_empty() {
            atoms.push_right(text);
        }
        if let Some(detail) = detail {
            atoms.push_right(
                egui::RichText::new(detail)
                    .size(FONT_CAPTION)
                    .color(palette.muted),
            );
        }
        let mut button = egui::Button::new(atoms).gap(BUTTON_CONTENT_GAP);
        if matches!(style, ButtonStyle::Dropdown(_)) {
            button = button.right_text(glyph(egui_material_icons::icons::ICON_EXPAND_MORE));
        }
        if primary {
            button = button.fill(palette.accent);
        }
        let radius = if matches!(
            style,
            ButtonStyle::Tab(_) | ButtonStyle::AnimatedTab { .. } | ButtonStyle::Primary
        ) {
            (height / 2.0) as u8
        } else {
            ACTION_BUTTON_RADIUS
        };
        let dropdown = matches!(style, ButtonStyle::Dropdown(_));
        if let ButtonStyle::Dropdown(Some(width)) = style {
            button = button.min_size(Vec2::new((width - 2.0 * padding.x).max(0.0), height));
        } else {
            button = button.min_size(Vec2::new(0.0, height));
        }
        let response = ui.add(
            button
                .truncate()
                .selected(selected)
                .frame_when_inactive(primary || selected || dropdown)
                .corner_radius(CornerRadius::same(radius)),
        );
        if matches!(style, ButtonStyle::Tab(_) | ButtonStyle::AnimatedTab { .. }) {
            let accessible_label =
                detail.map_or_else(|| label.to_owned(), |detail| format!("{label} {detail}"));
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Tab, response.enabled(), &accessible_label)
            });
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.clear_toggled();
                node.set_selected(selected);
            });
        }
        response
    })
    .inner
}
