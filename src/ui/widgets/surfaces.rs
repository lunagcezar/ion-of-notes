//! Shared semantic frames, modal sizing, and outside dismissal.

use crate::ui::constants::{
    DIALOG_PADDING, DIALOG_RADIUS, DIALOG_WIDE_PADDING, FORM_DIALOG_INSET, POPOVER_PADDING,
    POPOVER_RADIUS, SPACE_14, STROKE_HAIRLINE,
};
use crate::ui::palette::Palette;
use egui::{Align2, CornerRadius, Margin, Rect, Stroke, Vec2};

/// Semantic container surfaces. Components choose the role; the frame owns the
/// fill, stroke, radius and padding so they cannot drift apart (spec-182).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum SurfaceKind {
    /// Floating settings, history and picker windows.
    Dialog,
    /// Context menus, reactions and block comments.
    Popover,
}

/// Build the shared frame for one semantic surface.
pub(in crate::ui) fn surface_frame(palette: &Palette, kind: SurfaceKind) -> egui::Frame {
    match kind {
        SurfaceKind::Dialog => egui::Frame::NONE
            .fill(palette.content)
            .corner_radius(CornerRadius::same(DIALOG_RADIUS))
            .inner_margin(Margin::same(DIALOG_WIDE_PADDING as i8))
            .stroke(Stroke::new(STROKE_HAIRLINE, palette.border)),
        SurfaceKind::Popover => popover_frame_compact(palette),
    }
}

/// A compact window frame shared by the popovers.
pub(in crate::ui) fn popover_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .inner_margin(Margin::same(SPACE_14 as i8))
        .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
}

/// A compact window frame shared by the context popovers.
pub(in crate::ui) fn popover_frame_compact(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .corner_radius(CornerRadius::same(POPOVER_RADIUS))
        .inner_margin(Margin::same(POPOVER_PADDING as i8))
        .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
}

/// A centered floating dialog that leaves the workspace available behind it.
pub(in crate::ui) fn centered_dialog(
    id: &'static str,
    size: Vec2,
    frame: egui::Frame,
) -> egui::Window<'static> {
    egui::Window::new(id)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(frame)
}

/// Shared card frame for rows embedded in a floating dialog.
pub(in crate::ui) fn callout_card(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.callout)
        .corner_radius(CornerRadius::same(POPOVER_RADIUS))
        .inner_margin(Margin::same(DIALOG_PADDING as i8))
}

pub(in crate::ui) fn menu_popup<'a>(button: &egui::Response, palette: &Palette) -> egui::Popup<'a> {
    egui::Popup::menu(button)
        .frame(popover_frame_compact(palette))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// A modal form with the common frame and width constraint.
pub(in crate::ui) fn form_dialog<R>(
    ctx: &egui::Context,
    id: egui::Id,
    preferred_width: f32,
    palette: &Palette,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    let width = (ctx.viewport_rect().width() - 2.0 * FORM_DIALOG_INSET).clamp(0.0, preferred_width);
    egui::Modal::new(id)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(width);
            body(ui)
        })
}

/// True on a completed pointer click outside this floating surface.
pub(in crate::ui) fn clicked_outside(ctx: &egui::Context, bounds: Rect) -> bool {
    ctx.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|position| !bounds.contains(position))
    })
}
