//! Text hit testing and selection highlights use the editor's laid-out glyphs.

use super::selection_rects;
use egui::{Galley, Id, Pos2, Rect, Shape, Ui, layers::ShapeIdx};
use std::{ops::Range, sync::Arc};

pub(super) fn text_press_id(page: &str) -> Id {
    Id::unique(("block_text_press", page))
}

#[derive(Debug, Clone)]
pub(super) struct SelectionLayout {
    pub galley: Arc<Galley>,
    pub origin: Pos2,
    pub clip: Rect,
    pub highlight: ShapeIdx,
}

impl SelectionLayout {
    pub fn offset(&self, pointer: Pos2) -> usize {
        self.galley.cursor_from_pos(pointer - self.origin).index.0
    }

    pub fn paint(&self, ui: &Ui, range: Range<usize>) -> Option<Rect> {
        let color = ui.visuals().selection.bg_fill;
        let rects: Vec<_> = selection_rects(&self.galley, range.start, range.end)
            .into_iter()
            .map(|rect| rect.translate(self.origin.to_vec2()).intersect(self.clip))
            .filter(|rect| rect.is_positive())
            .collect();
        ui.painter().set(
            self.highlight,
            Shape::Vec(
                rects
                    .iter()
                    .map(|rect| Shape::rect_filled(*rect, 0.0, color))
                    .collect(),
            ),
        );
        rects.into_iter().reduce(Rect::union)
    }

    /// Highlight a covered row whose text is empty and has no glyph rects.
    pub fn paint_row(&self, ui: &Ui, rect: Rect) {
        ui.painter().set(
            self.highlight,
            Shape::rect_filled(rect, 0.0, ui.visuals().selection.bg_fill),
        );
    }
}
