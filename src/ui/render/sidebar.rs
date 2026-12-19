//! Compose the sidebar layout around its navigation and customization.

mod customize;
mod drag_drop;
mod footer;
mod navigation;
mod page_tree;
mod shortcuts;
mod tabs;

pub(in crate::ui) use customize::render_sidebar_customize;
pub(in crate::ui) use tabs::{sidebar_icon_picker, sidebar_tab_icon};

use self::footer::render_sidebar_bottom;
use self::navigation::render_sidebar_default;
use self::tabs::render_sidebar_tabs;
use crate::i18n;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::commands::SearchCommand;
use crate::ui::constants::FONT_CAPTION;
use crate::ui::constants::FONT_ROW;
use crate::ui::constants::ICON_SIZE;
use crate::ui::constants::ROW_RADIUS;
use crate::ui::constants::SIDEBAR_BOTTOM_RESERVE;
use crate::ui::constants::SIDEBAR_CONTENT_PADDING;
use crate::ui::constants::SIDEBAR_MIN_SCROLL_HEIGHT;
use crate::ui::constants::SIDEBAR_SEARCH_HEIGHT;
use crate::ui::constants::SPACE_8;
use crate::ui::constants::SPACE_10;
use crate::ui::constants::SPACE_34;
use crate::ui::constants::STROKE_HAIRLINE;
use crate::ui::icons::draw_search;
use crate::ui::palette::Palette;
use crate::ui::view::ViewState;
use egui::Align2;
use egui::CornerRadius;
use egui::FontId;
use egui::Rect;
use egui::Sense;
use egui::Stroke;
use egui::Vec2;

/// Narrow view consumed by the sidebar renderer (spec-377).
pub(crate) struct SidebarView<'a> {
    pub(super) settings: &'a crate::ui::view::SettingsView,
    pub(super) sidebar_customize: bool,
    pub(super) sidebar_layout: &'a crate::model::SidebarLayout,
    pub(super) workspace_menu_open: bool,
    pub(super) library_open: bool,
    pub(super) library_shared: &'a std::sync::Arc<std::collections::HashSet<String>>,
    pub(super) current_page: String,
    pub(super) tree_rows: &'a std::sync::Arc<Vec<crate::ui::sidebar_rows::TreeRow>>,
    pub(super) inbox_open: bool,
}

impl<'a> From<&'a ViewState> for SidebarView<'a> {
    fn from(view: &'a ViewState) -> Self {
        Self {
            settings: &view.settings,
            sidebar_customize: view.sidebar_customize,
            sidebar_layout: &view.sidebar_layout,
            workspace_menu_open: view.workspace_menu_open,
            library_open: view.library_open,
            library_shared: &view.library_shared,
            current_page: view.current_page.clone(),
            tree_rows: &view.tree_rows,
            inbox_open: view.inbox_open,
        }
    }
}
pub(crate) fn render_sidebar(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &SidebarView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let _span = tracing::trace_span!("ui.render_sidebar").entered();
    let width = ui.available_width();
    ui.add_space(SIDEBAR_CONTENT_PADDING);

    // Search box with the Ctrl+K hint.
    let (rect, search_resp) =
        ui.allocate_exact_size(Vec2::new(width, SIDEBAR_SEARCH_HEIGHT), Sense::click());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(ROW_RADIUS),
        Stroke::new(STROKE_HAIRLINE, palette.border),
        egui::StrokeKind::Inside,
    );
    draw_search(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_10, (SIDEBAR_SEARCH_HEIGHT - ICON_SIZE) / 2.0),
            Vec2::splat(ICON_SIZE),
        ),
        palette.muted,
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_34, SIDEBAR_SEARCH_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        i18n::t("search_or_ask"),
        FontId::proportional(FONT_ROW),
        palette.muted,
    );
    ui.painter().text(
        rect.max + Vec2::new(-SPACE_10, -SIDEBAR_SEARCH_HEIGHT / 2.0),
        Align2::RIGHT_CENTER,
        "Ctrl+K",
        FontId::proportional(FONT_CAPTION),
        palette.muted,
    );
    if search_resp.clicked() {
        commands.push(Command::Search(SearchCommand::OpenSearch));
    }

    ui.add_space(SIDEBAR_CONTENT_PADDING);

    // The page list scrolls when it grows beyond the space left above the
    // fixed bottom group (spec-013: sidebar overflow).
    let bottom_reserve = SIDEBAR_BOTTOM_RESERVE;
    let scroll_height = (ui.available_height() - bottom_reserve).max(SIDEBAR_MIN_SCROLL_HEIGHT);
    crate::ui::autoscroll::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(scroll_height)
        .show(ui, |ui| {
            ui.set_width(width);
            let customize = view.sidebar_customize && !view.settings.open;
            render_sidebar_tabs(ui, view.sidebar_layout, customize, palette, commands);
            ui.add_space(SPACE_8);
            if customize {
                render_sidebar_customize(ui, ws, view.sidebar_layout, palette, commands, width);
            } else {
                render_sidebar_default(ui, ws, view, palette, commands, width);
            }
        });

    // Bottom group: anchored to the bottom of the sidebar.
    render_sidebar_bottom(ui, ws, view, palette, commands, width);
}
