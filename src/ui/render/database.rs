//! Inline table database: table view, status chips and board view.

use crate::model::Page;
use crate::ui::constants as metrics;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Rect, Sense, Vec2};

use super::super::commands::{Command, DatabaseDisplay};
use super::super::format::format_number;
use super::super::palette::{Palette, status_color};
use super::super::view::ViewState;
use super::super::widgets::{ButtonStyle, action_button, tab_button};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_database(
    ui: &mut egui::Ui,
    page: &mut Page,
    view: &ViewState,
    width: f32,
    gutter: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        ui.add_space(gutter);
        for (display, title) in [
            (DatabaseDisplay::Table, "Table"),
            (DatabaseDisplay::Board, "Board"),
            (DatabaseDisplay::Calendar, "Calendar"),
        ] {
            if tab_button(
                ui,
                title,
                view.settings.database_display == display,
                None,
                palette,
            )
            .clicked()
            {
                commands.push(Command::SetDatabaseDisplay(display));
            }
        }
        ui.add_space(metrics::SPACE_12);
        ui.label(
            egui::RichText::new(format!(
                "{} rows",
                format_number(page.rows.len() as f64, view.settings.number_format)
            ))
            .size(metrics::FONT_CAPTION)
            .color(palette.muted),
        );
    });
    ui.add_space(metrics::SPACE_8);
    ui.separator();

    match view.settings.database_display {
        DatabaseDisplay::Table => render_table(ui, page, width, gutter, palette, commands),
        DatabaseDisplay::Board => render_board(ui, page, width, palette),
        DatabaseDisplay::Calendar => {
            let today = view
                .settings
                .device
                .time_zone
                .convert(chrono::Utc::now().fixed_offset())
                .date_naive();
            ui.horizontal_top(|ui| {
                ui.add_space(gutter);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    crate::ui::calendar::render(
                        ui,
                        page,
                        today,
                        view.settings.device.monday_first,
                        palette,
                    );
                });
            });
        }
    }
}

pub(super) fn header_cell(ui: &mut egui::Ui, width: f32, text: &str, palette: &Palette) {
    ui.add_sized(
        Vec2::new(width, 22.0),
        egui::Label::new(
            egui::RichText::new(text)
                .size(metrics::FONT_CAPTION)
                .strong()
                .color(palette.muted),
        ),
    );
}

fn render_table(
    ui: &mut egui::Ui,
    page: &mut Page,
    width: f32,
    gutter: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let name_w = (width * 0.40).max(metrics::DATABASE_NAME_MIN_WIDTH);
    let status_w = (width * 0.22).max(metrics::DATABASE_STATUS_MIN_WIDTH);
    let assignee_w = (width * 0.16).max(metrics::DATABASE_ASSIGNEE_MIN_WIDTH);
    let due_w = (width * 0.16).max(metrics::DATABASE_ASSIGNEE_MIN_WIDTH);
    let viewport = ui.clip_rect();
    let interactive = ui.memory(|memory| memory.focused().is_some())
        || ui.input(|input| input.pointer.any_down());

    ui.horizontal(|ui| {
        ui.add_space(gutter);
        header_cell(ui, name_w, "Name", palette);
        header_cell(ui, status_w, "Status", palette);
        header_cell(ui, assignee_w, "Assignee", palette);
        header_cell(ui, due_w, "Due", palette);
    });
    ui.separator();

    for (index, row) in page.rows.iter_mut().enumerate() {
        let row_id = row.id.clone();
        let row_height = metrics::DATABASE_ROW_HEIGHT;
        let top = ui.cursor().top();
        if !interactive
            && crate::ui::block_outside_viewport(
                top,
                row_height,
                (viewport.top(), viewport.bottom()),
                400.0,
            )
        {
            ui.add_space(row_height);
            continue;
        }
        let clicked = egui::Frame::NONE
            .fill(if index % 2 == 1 {
                palette.callout
            } else {
                Color32::TRANSPARENT
            })
            .corner_radius(CornerRadius::same(metrics::ICON_RADIUS))
            .inner_margin(Margin::symmetric(4, 2))
            .show(ui, |ui| {
                let mut status_clicked = false;
                ui.horizontal(|ui| {
                    ui.add_space(gutter);
                    ui.add_sized(
                        Vec2::new(name_w, 24.0),
                        egui::TextEdit::singleline(&mut row.name)
                            .frame(egui::Frame::NONE)
                            .text_color(palette.text),
                    );
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(status_w - metrics::SPACE_12, metrics::SPACE_22),
                        Sense::click(),
                    );
                    let chip = Rect::from_min_size(
                        rect.min,
                        Vec2::new(
                            (rect.width() - metrics::DATABASE_CELL_WIDTH_PAD)
                                .max(metrics::DATABASE_CELL_MIN_WIDTH),
                            metrics::DATABASE_CELL_HEIGHT,
                        ),
                    );
                    ui.painter().rect_filled(
                        chip,
                        CornerRadius::same(metrics::ICON_RADIUS),
                        status_color(&row.status),
                    );
                    ui.painter().text(
                        chip.min
                            + Vec2::new(
                                metrics::DATABASE_CHIP_INSET_X,
                                metrics::DATABASE_CHIP_INSET_Y,
                            ),
                        Align2::LEFT_CENTER,
                        &row.status,
                        FontId::proportional(metrics::FONT_CAPTION),
                        palette.chip_text,
                    );
                    status_clicked = response.clicked();
                    ui.add_sized(
                        Vec2::new(assignee_w, 24.0),
                        egui::TextEdit::singleline(&mut row.assignee)
                            .frame(egui::Frame::NONE)
                            .text_color(palette.text),
                    );
                    ui.add_sized(
                        Vec2::new(due_w, 24.0),
                        egui::TextEdit::singleline(&mut row.due)
                            .frame(egui::Frame::NONE)
                            .text_color(palette.text),
                    );
                });
                status_clicked
            })
            .inner;
        if clicked {
            commands.push(Command::CycleStatus(row_id));
        }
    }
    ui.add_space(metrics::SPACE_6);
    if action_button(
        ui,
        "New row",
        ButtonStyle::Small,
        Some(egui_material_icons::icons::ICON_ADD),
        palette,
    )
    .clicked()
    {
        commands.push(Command::AddRow);
    }
}

fn render_board(ui: &mut egui::Ui, page: &mut Page, width: f32, palette: &Palette) {
    let statuses = ["Not started", "In progress", "Done"];
    let column_width = (width - 24.0) / 3.0;
    let groups: Vec<Vec<&crate::model::TableRow>> = statuses
        .iter()
        .map(|status| {
            page.rows
                .iter()
                .filter(|row| &row.status == status)
                .collect()
        })
        .collect();
    ui.columns(3, |columns| {
        for (index, status) in statuses.iter().enumerate() {
            let col = &mut columns[index];
            col.set_width(column_width);
            col.label(
                egui::RichText::new(*status)
                    .size(metrics::FONT_CAPTION)
                    .strong()
                    .color(palette.muted),
            );
            col.add_space(metrics::SPACE_6);
            for row in &groups[index] {
                egui::Frame::NONE
                    .fill(palette.callout)
                    .corner_radius(CornerRadius::same(metrics::ROW_RADIUS))
                    .inner_margin(Margin::same(metrics::SPACE_10 as i8))
                    .show(col, |ui| {
                        ui.set_width(column_width - metrics::DATABASE_COLUMN_GAP);
                        ui.label(egui::RichText::new(&row.name).color(palette.text));
                        ui.label(
                            egui::RichText::new(format!("{}  {}", row.assignee, row.due))
                                .size(metrics::FONT_MICRO)
                                .color(palette.muted),
                        );
                    });
                col.add_space(metrics::SPACE_6);
            }
            col.add_space(metrics::SPACE_6);
        }
    });
}
