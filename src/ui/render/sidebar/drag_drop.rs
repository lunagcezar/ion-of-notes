//! Collect sidebar drag targets and choose the nearest valid drop.

use crate::ui::constants::SPACE_64;
use egui::Pos2;
use egui::Rect;

/// One draggable item in customize-sidebar mode.
#[derive(Clone)]
pub(super) enum SidebarDrag {
    Section(String),
    Shortcut { section: String, shortcut: String },
}

/// One drop candidate recorded while the customize list is laid out.
#[derive(Clone)]
pub(super) struct SidebarDropTarget {
    pub(super) rect: Rect,
    pub(super) kind: SidebarDropKind,
}

#[derive(Clone)]
pub(super) enum SidebarDropKind {
    Section {
        index: usize,
    },
    Shortcut {
        section: String,
        shortcut: String,
        index: usize,
    },
}

/// The closest drop candidate for the item being dragged.
pub(super) fn nearest_drop_target<'a>(
    targets: &'a [SidebarDropTarget],
    pos: Pos2,
    drag: &SidebarDrag,
) -> Option<&'a SidebarDropTarget> {
    targets
        .iter()
        .filter(|target| {
            matches!(
                (drag, &target.kind),
                (SidebarDrag::Section(_), SidebarDropKind::Section { .. })
                    | (
                        SidebarDrag::Shortcut { .. },
                        SidebarDropKind::Shortcut { .. }
                    )
            )
        })
        .min_by(|a, b| {
            let da = rect_distance(a.rect, pos);
            let db = rect_distance(b.rect, pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .filter(|target| rect_distance(target.rect, pos) <= SPACE_64)
}

fn rect_distance(rect: Rect, pos: Pos2) -> f32 {
    let clamped = Pos2::new(
        pos.x.clamp(rect.left(), rect.right()),
        pos.y.clamp(rect.top(), rect.bottom()),
    );
    clamped.distance(pos)
}

pub(super) fn record_drop_target(ui: &egui::Ui, id: egui::Id, rect: Rect, kind: SidebarDropKind) {
    ui.ctx().data_mut(|data| {
        let mut targets = data
            .get_temp::<Vec<SidebarDropTarget>>(id)
            .unwrap_or_default();
        targets.push(SidebarDropTarget { rect, kind });
        data.insert_temp(id, targets);
    });
}
