//! Typed inline database: persisted view tabs, schema editor, table, board,
//! calendar and list rendering (specs 578-580).

use crate::model::{
    DataSource, DateValue, Decimal, OptionRef, Page, PageRef, Property, PropertyConfig, PropertyType,
    PropertyValue, RichText, View, ViewConfig, ViewGroup, ViewType, Workspace,
};
use std::collections::HashMap;

use crate::ui::constants as metrics;
use egui::{Color32, CornerRadius, Margin, Rect, Vec2};

use super::super::commands::{Command, DatabaseDisplay};
use super::super::format::format_number;
use super::super::palette::Palette;
use super::super::widgets::{ButtonStyle, action_button, tab_button};
use super::content::ContentView;

/// The typed database snapshot rendered for one page.
pub(super) struct DatabaseView {
    pub(super) page_id: String,
    pub(super) data_source: DataSource,
    pub(super) views: Vec<View>,
    pub(super) active_view: Option<View>,
    pub(super) rows: Vec<Page>,
    pub(super) groups: Vec<ViewGroup>,
    /// Related row labels by relation property id.
    pub(super) relation_targets: HashMap<String, Vec<(String, String)>>,
    /// Target properties by relation property id (for rollup configuration).
    pub(super) relation_properties: HashMap<String, Vec<(String, String)>>,
    /// Other data sources offered as relation targets.
    pub(super) available_targets: Vec<(String, String)>,
}

/// Stable egui key for the selected view of a page's inline database.
pub(super) fn view_selection_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("database_view_selection", page_id))
}

/// Snapshot the typed database for `page_id`, applying the selected or first
/// persisted view's filter/sort/group configuration.
pub(super) fn snapshot(
    workspace: &Workspace,
    page_id: &str,
    selected_view: Option<&str>,
) -> Option<DatabaseView> {
    let data_source = workspace.data_source_for_page(page_id)?.clone();
    let views: Vec<View> = workspace
        .views
        .iter()
        .filter(|view| view.data_source_id.as_deref() == Some(data_source.id.as_str()))
        .cloned()
        .collect();
    let active_view = selected_view
        .and_then(|selected| views.iter().find(|view| view.id == selected).cloned())
        .or_else(|| views.first().cloned());
    let (rows, groups) = if let Some(view) = &active_view {
        let indices = workspace.query_view_row_indices(view, None, None);
        let all_rows = workspace
            .data_source(&data_source.id)
            .map(|source| source.rows.as_slice())
            .unwrap_or(&[]);
        let rows = indices
            .iter()
            .filter_map(|&index| all_rows.get(index).cloned())
            .collect();
        let groups = if matches!(
            view.configuration,
            Some(ViewConfig::Board { .. } | ViewConfig::Calendar { .. })
        ) {
            workspace.group_view_rows_indices(view, &indices)
        } else {
            Vec::new()
        };
        (rows, groups)
    } else {
        (data_source.rows.clone(), Vec::new())
    };
    let mut relation_targets = HashMap::new();
    let mut relation_properties = HashMap::new();
    for property in data_source.properties.values() {
        if property.r#type != PropertyType::Relation {
            continue;
        }
        let targets = workspace
            .relation_targets(&data_source.id, &property.id)
            .map(|target| {
                target
                    .rows
                    .iter()
                    .map(|row| (row.id.clone(), row.title.clone()))
                    .collect()
            })
            .unwrap_or_default();
        relation_targets.insert(property.id.clone(), targets);
        let target_properties = workspace
            .relation_targets(&data_source.id, &property.id)
            .map(|target| {
                target
                    .properties
                    .values()
                    .map(|property| (property.id.clone(), property.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        relation_properties.insert(property.id.clone(), target_properties);
    }
    let available_targets = workspace
        .data_sources
        .iter()
        .filter(|source| !source.in_trash)
        .map(|source| {
            let title = source
                .title
                .iter()
                .map(RichText::plain_text)
                .collect::<Vec<_>>()
                .join("");
            (source.id.clone(), title)
        })
        .collect();
    Some(DatabaseView {
        page_id: page_id.to_string(),
        data_source,
        views,
        active_view,
        rows,
        groups,
        relation_targets,
        relation_properties,
        available_targets,
    })
}

fn property_type_label(kind: PropertyType) -> &'static str {
    match kind {
        PropertyType::Title => "Title",
        PropertyType::RichText => "Text",
        PropertyType::Number => "Number",
        PropertyType::Select => "Select",
        PropertyType::MultiSelect => "Multi-select",
        PropertyType::Status => "Status",
        PropertyType::Date => "Date",
        PropertyType::Checkbox => "Checkbox",
        PropertyType::Url => "URL",
        PropertyType::Email => "Email",
        PropertyType::PhoneNumber => "Phone",
        PropertyType::People => "People",
        PropertyType::Files => "Files",
        PropertyType::Relation => "Relation",
        PropertyType::Formula => "Formula",
        PropertyType::Rollup => "Rollup",
        PropertyType::CreatedTime => "Created time",
        PropertyType::CreatedBy => "Created by",
        PropertyType::LastEditedTime => "Last edited time",
        PropertyType::LastEditedBy => "Last edited by",
        PropertyType::UniqueId => "Unique ID",
    }
}

fn creatable_property_types() -> [PropertyType; 12] {
    [
        PropertyType::RichText,
        PropertyType::Number,
        PropertyType::Select,
        PropertyType::MultiSelect,
        PropertyType::Status,
        PropertyType::Date,
        PropertyType::Checkbox,
        PropertyType::Url,
        PropertyType::Email,
        PropertyType::Relation,
        PropertyType::Formula,
        PropertyType::Rollup,
    ]
}

fn property_options(property: &Property) -> Vec<OptionRef> {
    let options = match &property.config {
        PropertyConfig::Select { options }
        | PropertyConfig::MultiSelect { options }
        | PropertyConfig::Status { options, .. } => options,
        _ => return Vec::new(),
    };
    options
        .iter()
        .map(|option| OptionRef {
            id: option.id.clone(),
            name: option.name.clone(),
            color: option.color.clone(),
        })
        .collect()
}

fn properties_in_order(data_source: &DataSource) -> Vec<Property> {
    let mut properties: Vec<Property> = data_source.properties.values().cloned().collect();
    properties.sort_by(|a, b| {
        (a.r#type != PropertyType::Title, a.name.to_lowercase())
            .cmp(&(b.r#type != PropertyType::Title, b.name.to_lowercase()))
    });
    properties
}

fn cell_value(row: &Page, property: &Property) -> PropertyValue {
    row.properties
        .get(&property.id)
        .map(|value| value.value.clone())
        .unwrap_or_else(|| PropertyValue::clear(property.r#type))
}

fn text_value(kind: PropertyType, text: String) -> PropertyValue {
    match kind {
        PropertyType::Title => PropertyValue::Title(vec![RichText::text(text)]),
        PropertyType::RichText => PropertyValue::RichText(vec![RichText::text(text)]),
        PropertyType::Number => PropertyValue::Number(if text.trim().is_empty() {
            None
        } else {
            Decimal::parse(text.trim())
        }),
        PropertyType::Date => PropertyValue::Date(if text.trim().is_empty() {
            None
        } else {
            Some(DateValue::new(text.trim()))
        }),
        PropertyType::Url => PropertyValue::Url((!text.is_empty()).then_some(text)),
        PropertyType::Email => PropertyValue::Email((!text.is_empty()).then_some(text)),
        PropertyType::PhoneNumber => {
            PropertyValue::PhoneNumber((!text.is_empty()).then_some(text))
        }
        _ => PropertyValue::RichText(vec![RichText::text(text)]),
    }
}

fn editable_text(kind: PropertyType) -> bool {
    matches!(
        kind,
        PropertyType::Title
            | PropertyType::RichText
            | PropertyType::Number
            | PropertyType::Date
            | PropertyType::Url
            | PropertyType::Email
            | PropertyType::PhoneNumber
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_database(
    ui: &mut egui::Ui,
    database: &DatabaseView,
    view: &ContentView,
    width: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let data_source = &database.data_source;
    ui.horizontal(|ui| {
        if database.views.is_empty() {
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
        } else {
            for saved in &database.views {
                let selected = database
                    .active_view
                    .as_ref()
                    .is_some_and(|active| active.id == saved.id);
                if tab_button(ui, &saved.name, selected, None, palette).clicked() {
                    ui.data_mut(|data| {
                        data.insert_temp(view_selection_id(&database.page_id), saved.id.clone());
                    });
                }
            }
        }
        ui.add_space(metrics::SPACE_12);
        ui.label(
            egui::RichText::new(format!(
                "{} rows",
                format_number(database.rows.len() as f64, view.settings.number_format)
            ))
            .size(metrics::FONT_CAPTION)
            .color(palette.muted),
        );
        for (kind, label) in [
            (ViewType::Table, "+ Table"),
            (ViewType::Board, "+ Board"),
            (ViewType::Calendar, "+ Calendar"),
            (ViewType::List, "+ List"),
            (ViewType::Gallery, "+ Gallery"),
            (ViewType::Timeline, "+ Timeline"),
            (ViewType::Chart, "+ Chart"),
        ] {
            let supported = match kind {
                ViewType::Board => data_source.properties.values().any(|property| {
                    matches!(property.r#type, PropertyType::Status | PropertyType::Select)
                }),
                ViewType::Calendar | ViewType::Timeline => data_source
                    .properties
                    .values()
                    .any(|property| property.r#type == PropertyType::Date),
                ViewType::Chart => data_source
                    .properties
                    .values()
                    .any(|property| property.r#type == PropertyType::Number),
                _ => true,
            };
            if supported
                && action_button(ui, label, ButtonStyle::Small, None, palette).clicked()
            {
                commands.push(Command::CreateDatabaseView {
                    data_source_id: data_source.id.clone(),
                    kind,
                });
            }
        }
    });
    ui.add_space(metrics::SPACE_8);
    render_schema(ui, database, palette, commands);
    ui.separator();

    let view_type = database
        .active_view
        .as_ref()
        .map(|view| view.r#type)
        .unwrap_or(ViewType::Table);
    match view_type {
        ViewType::Board => render_board(ui, database, width, palette),
        ViewType::Calendar => {
            let today = view
                .settings
                .device
                .time_zone
                .convert(jiff::Timestamp::now())
                .date();
            crate::ui::calendar::render_groups(
                ui,
                &database.page_id,
                &database.groups,
                today,
                view.settings.device.monday_first,
                palette,
            );
        }
        ViewType::List => render_list(ui, database, palette),
        ViewType::Gallery => render_gallery(ui, database, width, palette),
        ViewType::Timeline => {
            let today = view
                .settings
                .device
                .time_zone
                .convert(jiff::Timestamp::now())
                .date();
            crate::ui::calendar::render_groups(
                ui,
                &database.page_id,
                &database.groups,
                today,
                view.settings.device.monday_first,
                palette,
            );
        }
        ViewType::Chart => render_chart(ui, database, width, palette),
        _ => render_table(ui, database, width, palette, commands),
    }
}

fn render_schema(
    ui: &mut egui::Ui,
    database: &DatabaseView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let data_source = &database.data_source;
    egui::CollapsingHeader::new("Fields")
        .id_salt(("database_schema", &data_source.id))
        .default_open(false)
        .show(ui, |ui| {
            for property in properties_in_order(data_source) {
                ui.push_id((&data_source.id, &property.id), |ui| {
                    ui.horizontal(|ui| {
                        let mut name = property.name.clone();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut name)
                                    .desired_width(metrics::SPACE_40 * 4.0),
                            )
                            .changed()
                        {
                            commands.push(Command::RenameDatabaseProperty {
                                data_source_id: data_source.id.clone(),
                                property_id: property.id.clone(),
                                name,
                            });
                        }
                        ui.label(
                            egui::RichText::new(property_type_label(property.r#type))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                        if property.r#type != PropertyType::Title
                            && action_button(ui, "Remove", ButtonStyle::Small, None, palette)
                                .clicked()
                        {
                            commands.push(Command::DeleteDatabaseProperty {
                                data_source_id: data_source.id.clone(),
                                property_id: property.id.clone(),
                            });
                        }
                    });
                    if property.r#type == PropertyType::Formula {
                        let expression = match &property.config {
                            PropertyConfig::Formula { expression } => expression.clone(),
                            _ => String::new(),
                        };
                        let mut draft = ui.data(|data| {
                            data.get_temp::<String>(egui::Id::unique((
                                "formula_expression_draft",
                                &data_source.id,
                                &property.id,
                            )))
                            .unwrap_or(expression)
                        });
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut draft)
                                .desired_width(metrics::SPACE_40 * 7.0)
                                .hint_text("Formula, e.g. Price * Quantity"),
                        );
                        if response.changed() {
                            commands.push(Command::SetFormulaExpression {
                                data_source_id: data_source.id.clone(),
                                property_id: property.id.clone(),
                                expression: draft.clone(),
                            });
                        }
                        ui.data_mut(|data| {
                            data.insert_temp(
                                egui::Id::unique((
                                    "formula_expression_draft",
                                    &data_source.id,
                                    &property.id,
                                )),
                                draft,
                            );
                        });
                    }
                    if property.r#type == PropertyType::Rollup {
                        render_rollup_config(
                            ui,
                            database,
                            &property,
                            palette,
                            commands,
                        );
                    }
                    if matches!(
                        property.config,
                        PropertyConfig::Select { .. }
                            | PropertyConfig::MultiSelect { .. }
                            | PropertyConfig::Status { .. }
                    ) {
                        let options = property_options(&property);
                        ui.horizontal_wrapped(|ui| {
                            for option in &options {
                                ui.label(
                                    egui::RichText::new(&option.name)
                                        .size(metrics::FONT_CAPTION)
                                        .color(palette.muted),
                                );
                            }
                            let key = egui::Id::unique((
                                "new_database_option",
                                &data_source.id,
                                &property.id,
                            ));
                            let mut name = ui
                                .data(|data| data.get_temp::<String>(key).unwrap_or_default());
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut name)
                                    .desired_width(110.0)
                                    .hint_text("Add option"),
                            );
                            if action_button(
                                ui,
                                "Add",
                                ButtonStyle::Small,
                                None,
                                palette,
                            )
                            .clicked()
                                && !name.trim().is_empty()
                            {
                                commands.push(Command::AddDatabaseOption {
                                    data_source_id: data_source.id.clone(),
                                    property_id: property.id.clone(),
                                    name: name.trim().to_string(),
                                });
                                name.clear();
                            }
                            if response.changed() || name.is_empty() {
                                ui.data_mut(|data| data.insert_temp(key, name));
                            }
                        });
                    }
                });
            }

            ui.separator();
            let name_key = egui::Id::unique(("new_property_name", &data_source.id));
            let kind_key = egui::Id::unique(("new_property_kind", &data_source.id));
            let mut name = ui
                .data(|data| data.get_temp::<String>(name_key).unwrap_or_default());
            let mut kind = ui
                .data(|data| {
                    data.get_temp::<PropertyType>(kind_key)
                        .unwrap_or(PropertyType::RichText)
                });
            let target_key = egui::Id::unique(("new_relation_target", &data_source.id));
            let single_key = egui::Id::unique(("new_relation_single", &data_source.id));
            let mut target = ui.data(|data| {
                data.get_temp::<String>(target_key)
                    .or_else(|| database.available_targets.first().map(|(id, _)| id.clone()))
                    .unwrap_or_default()
            });
            let mut single = ui.data(|data| data.get_temp::<bool>(single_key).unwrap_or(true));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .desired_width(metrics::SPACE_40 * 4.0)
                        .hint_text("New field name"),
                );
                egui::ComboBox::from_id_salt(("new_property_kind_combo", &data_source.id))
                    .selected_text(property_type_label(kind))
                    .show_ui(ui, |ui| {
                        for option in creatable_property_types() {
                            ui.selectable_value(
                                &mut kind,
                                option,
                                property_type_label(option),
                            );
                        }
                    });
                if kind == PropertyType::Relation {
                    let target_label = database
                        .available_targets
                        .iter()
                        .find(|(id, _)| id == &target)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_else(|| "Choose source".to_string());
                    egui::ComboBox::from_id_salt(("relation_target_combo", &data_source.id))
                        .selected_text(target_label)
                        .show_ui(ui, |ui| {
                            for (id, title) in &database.available_targets {
                                ui.selectable_value(&mut target, id.clone(), title);
                            }
                        });
                    ui.checkbox(&mut single, "Single");
                }
                if action_button(ui, "Add field", ButtonStyle::Small, None, palette).clicked()
                    && !name.trim().is_empty()
                    && (kind != PropertyType::Relation || !target.is_empty())
                {
                    if kind == PropertyType::Relation {
                        commands.push(Command::AddRelationProperty {
                            data_source_id: data_source.id.clone(),
                            name: name.trim().to_string(),
                            target_data_source_id: target.clone(),
                            single_property: single,
                        });
                    } else {
                        commands.push(Command::AddDatabaseProperty {
                            data_source_id: data_source.id.clone(),
                            name: name.trim().to_string(),
                            kind,
                        });
                    }
                    name.clear();
                }
            });
            ui.data_mut(|data| {
                data.insert_temp(name_key, name);
                data.insert_temp(kind_key, kind);
                data.insert_temp(target_key, target);
                data.insert_temp(single_key, single);
            });
        });
}

fn render_rollup_config(
    ui: &mut egui::Ui,
    database: &DatabaseView,
    property: &Property,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let data_source = &database.data_source;
    let (mut relation_id, mut target_property_id, mut function) =
        match &property.config {
            PropertyConfig::Rollup {
                relation_property_id,
                rollup_property_id,
                function,
            } => (
                relation_property_id.clone(),
                rollup_property_id.clone(),
                function.clone(),
            ),
            _ => (String::new(), String::new(), "count".to_string()),
        };
    let relations: Vec<(String, String)> = data_source
        .properties
        .values()
        .filter(|property| property.r#type == PropertyType::Relation)
        .map(|property| (property.id.clone(), property.name.clone()))
        .collect();
    if relation_id.is_empty() && !relations.is_empty() {
        relation_id = relations[0].0.clone();
    }
    let target_properties = database
        .relation_properties
        .get(&relation_id)
        .cloned()
        .unwrap_or_default();
    let functions = [
        ("count", "Count"),
        ("sum", "Sum"),
        ("average", "Average"),
        ("min", "Min"),
        ("max", "Max"),
        ("show_original", "Show original"),
    ];
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Relation")
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
        let relation_label = relations
            .iter()
            .find(|(id, _)| id == &relation_id)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| "None".to_string());
        egui::ComboBox::from_id_salt(("rollup_relation", &data_source.id, &property.id))
            .selected_text(relation_label)
            .show_ui(ui, |ui| {
                for (id, name) in &relations {
                    if ui
                        .selectable_value(&mut relation_id, id.clone(), name)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        ui.label(
            egui::RichText::new("Property")
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
        let target_label = target_properties
            .iter()
            .find(|(id, _)| id == &target_property_id)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| "None".to_string());
        egui::ComboBox::from_id_salt(("rollup_target", &data_source.id, &property.id))
            .selected_text(target_label)
            .show_ui(ui, |ui| {
                for (id, name) in &target_properties {
                    if ui
                        .selectable_value(&mut target_property_id, id.clone(), name)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
        let function_label = functions
            .iter()
            .find(|(id, _)| *id == function)
            .map(|(_, label)| *label)
            .unwrap_or(function.as_str());
        egui::ComboBox::from_id_salt(("rollup_function", &data_source.id, &property.id))
            .selected_text(function_label)
            .show_ui(ui, |ui| {
                for (id, label) in functions {
                    if ui
                        .selectable_value(&mut function, id.to_string(), label)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
    });
    if changed {
        commands.push(Command::SetRollupConfig {
            data_source_id: data_source.id.clone(),
            property_id: property.id.clone(),
            relation_property_id: relation_id,
            rollup_property_id: target_property_id,
            function,
        });
    }
}

fn render_table(
    ui: &mut egui::Ui,
    database: &DatabaseView,
    width: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let data_source = &database.data_source;
    let properties = properties_in_order(data_source);
    let row_action_width = 64.0;
    let usable = (width - row_action_width - metrics::SPACE_8).max(1.0);
    let col_width = (usable / properties.len().max(1) as f32).clamp(120.0, 260.0);
    let table_width = col_width * properties.len() as f32 + row_action_width;

    crate::ui::autoscroll::ScrollArea::horizontal()
        .id_salt(("database_table", &data_source.id))
        .max_width(width)
        .show(ui, |ui| {
            ui.set_min_width(table_width);
            ui.horizontal(|ui| {
                for property in &properties {
                    header_cell(ui, col_width, &property.name, palette);
                }
                header_cell(ui, row_action_width, "", palette);
            });
            ui.separator();

            for (index, row) in database.rows.iter().enumerate() {
                let row_id = row.id.clone();
                egui::Frame::NONE
                    .fill(if index % 2 == 1 {
                        palette.callout
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(CornerRadius::same(metrics::ICON_RADIUS))
                    .inner_margin(Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for property in &properties {
                                ui.push_id((&row_id, &property.id), |ui| {
                                    render_cell(
                                        ui,
                                        &row_id,
                                        row,
                                        property,
                                        col_width,
                                        palette,
                                        database,
                                        commands,
                                    );
                                });
                            }
                            if action_button(ui, "×", ButtonStyle::Small, None, palette)
                                .on_hover_text("Delete row")
                                .clicked()
                            {
                                commands.push(Command::DeleteDatabaseRow {
                                    data_source_id: data_source.id.clone(),
                                    row_id: row_id.clone(),
                                });
                            }
                        });
                    });
            }
        });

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
        commands.push(Command::AddDatabaseRow {
            data_source_id: data_source.id.clone(),
        });
    }
}

fn render_cell(
    ui: &mut egui::Ui,
    row_id: &str,
    row: &Page,
    property: &Property,
    width: f32,
    palette: &Palette,
    database: &DatabaseView,
    commands: &mut Vec<Command>,
) {
    let value = cell_value(row, property);
    if editable_text(property.r#type) {
        let mut text = value.display_text();
        let response = ui.add_sized(
            Vec2::new(width, 24.0),
            egui::TextEdit::singleline(&mut text)
                .desired_width(width)
                .frame(egui::Frame::NONE)
                .text_color(palette.text),
        );
        if response.changed() {
            commands.push(Command::SetDatabaseCell {
                row_id: row_id.to_string(),
                property_id: property.id.clone(),
                value: text_value(property.r#type, text),
            });
        }
        return;
    }
    match property.r#type {
        PropertyType::Checkbox => {
            let mut checked = matches!(value, PropertyValue::Checkbox(true));
            if ui
                .add_sized(Vec2::new(width, 24.0), egui::Checkbox::new(&mut checked, ""))
                .changed()
            {
                commands.push(Command::SetDatabaseCell {
                    row_id: row_id.to_string(),
                    property_id: property.id.clone(),
                    value: PropertyValue::Checkbox(checked),
                });
            }
        }
        PropertyType::Select | PropertyType::Status => {
            let options = property_options(property);
            let current = match &value {
                PropertyValue::Select(Some(option)) | PropertyValue::Status(Some(option)) => {
                    Some(option.clone())
                }
                _ => None,
            };
            let label = current
                .as_ref()
                .map(|option| option.name.clone())
                .unwrap_or_else(|| "Empty".to_string());
            egui::ComboBox::from_id_salt(("database_cell", row_id, &property.id))
                .width(width)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), "Empty").clicked() {
                        commands.push(Command::SetDatabaseCell {
                            row_id: row_id.to_string(),
                            property_id: property.id.clone(),
                            value: match property.r#type {
                                PropertyType::Status => PropertyValue::Status(None),
                                _ => PropertyValue::Select(None),
                            },
                        });
                    }
                    for option in &options {
                        let selected = current
                            .as_ref()
                            .is_some_and(|current| current.id == option.id);
                        if ui.selectable_label(selected, &option.name).clicked() {
                            commands.push(Command::SetDatabaseCell {
                                row_id: row_id.to_string(),
                                property_id: property.id.clone(),
                                value: match property.r#type {
                                    PropertyType::Status => {
                                        PropertyValue::Status(Some(option.clone()))
                                    }
                                    _ => PropertyValue::Select(Some(option.clone())),
                                },
                            });
                        }
                    }
                });
        }
        PropertyType::Relation => {
            let current_ids: Vec<String> = match &value {
                PropertyValue::Relation(targets) => {
                    targets.iter().map(|target| target.id.clone()).collect()
                }
                _ => Vec::new(),
            };
            let targets = database
                .relation_targets
                .get(&property.id)
                .cloned()
                .unwrap_or_default();
            let label = if current_ids.is_empty() {
                "Empty".to_string()
            } else {
                current_ids
                    .iter()
                    .map(|id| {
                        targets
                            .iter()
                            .find(|(target_id, _)| target_id == id)
                            .map(|(_, title)| title.clone())
                            .unwrap_or_else(|| id.clone())
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let single = matches!(
                property.config,
                PropertyConfig::Relation {
                    single_property: true,
                    ..
                }
            );
            egui::ComboBox::from_id_salt(("database_relation", row_id, &property.id))
                .width(width)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (target_id, title) in &targets {
                        let selected = current_ids.contains(target_id);
                        if ui.selectable_label(selected, title).clicked() {
                            let mut next = if single {
                                Vec::new()
                            } else {
                                current_ids.clone()
                            };
                            if selected {
                                next.retain(|id| id != target_id);
                            } else {
                                if single {
                                    next.clear();
                                }
                                next.push(target_id.clone());
                            }
                            commands.push(Command::SetDatabaseCell {
                                row_id: row_id.to_string(),
                                property_id: property.id.clone(),
                                value: PropertyValue::Relation(
                                    next.into_iter().map(|id| PageRef { id }).collect(),
                                ),
                            });
                        }
                    }
                });
        }
        PropertyType::MultiSelect => {
            let options = property_options(property);
            let mut text = match &value {
                PropertyValue::MultiSelect(values) => values
                    .iter()
                    .map(|option| option.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            let response = ui.add_sized(
                Vec2::new(width, 24.0),
                egui::TextEdit::singleline(&mut text)
                    .desired_width(width)
                    .frame(egui::Frame::NONE)
                    .text_color(palette.text),
            );
            if response.changed() {
                let selected: Vec<OptionRef> = text
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .filter_map(|name| {
                        options
                            .iter()
                            .find(|option| option.name.eq_ignore_ascii_case(name))
                            .cloned()
                    })
                    .collect();
                commands.push(Command::SetDatabaseCell {
                    row_id: row_id.to_string(),
                    property_id: property.id.clone(),
                    value: PropertyValue::MultiSelect(selected),
                });
            }
        }
        _ => {
            let text = value.display_text();
            ui.add_sized(
                Vec2::new(width, 24.0),
                egui::Label::new(egui::RichText::new(text).color(palette.muted)),
            );
        }
    }
}

fn header_cell(ui: &mut egui::Ui, width: f32, text: &str, palette: &Palette) {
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

fn render_board(ui: &mut egui::Ui, database: &DatabaseView, width: f32, palette: &Palette) {
    let groups = if database.groups.is_empty() {
        vec![ViewGroup {
            id: "all".to_string(),
            name: "All".to_string(),
            color: "default".to_string(),
            pages: database.rows.clone(),
        }]
    } else {
        database.groups.clone()
    };
    let columns = groups.len().max(1);
    let column_width = ((width - 24.0) / columns as f32).max(120.0);
    ui.columns(columns, |ui_columns| {
        for (index, group) in groups.iter().enumerate() {
            let column = &mut ui_columns[index];
            column.set_width(column_width);
            column.label(
                egui::RichText::new(&group.name)
                    .size(metrics::FONT_CAPTION)
                    .strong()
                    .color(if group.color == "default" {
                        palette.muted
                    } else {
                        palette.text
                    }),
            );
            column.add_space(metrics::SPACE_6);
            for row in &group.pages {
                egui::Frame::NONE
                    .fill(palette.callout)
                    .corner_radius(CornerRadius::same(metrics::ROW_RADIUS))
                    .inner_margin(Margin::same(metrics::SPACE_10 as i8))
                    .show(column, |ui| {
                        ui.set_width(column_width - metrics::DATABASE_COLUMN_GAP);
                        ui.label(egui::RichText::new(&row.title).color(palette.text));
                    });
                column.add_space(metrics::SPACE_6);
            }
        }
    });
}

fn render_gallery(ui: &mut egui::Ui, database: &DatabaseView, width: f32, palette: &Palette) {
    if database.rows.is_empty() {
        ui.label(
            egui::RichText::new("No cards yet")
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
        return;
    }
    let columns = ((width / 180.0).floor() as usize).clamp(1, 4);
    let card_width = (width - 12.0 * (columns.saturating_sub(1)) as f32) / columns as f32;
    let rows = database.rows.chunks(columns);
    for row in rows {
        ui.horizontal(|ui| {
            for page in row {
                egui::Frame::NONE
                    .fill(palette.callout)
                    .corner_radius(CornerRadius::same(metrics::ROW_RADIUS))
                    .inner_margin(Margin::same(metrics::SPACE_10 as i8))
                    .show(ui, |ui| {
                        ui.set_width(card_width);
                        ui.set_min_height(64.0);
                        ui.label(egui::RichText::new(&page.title).color(palette.text));
                        for property in database.data_source.properties.values() {
                            if property.r#type == PropertyType::Title {
                                continue;
                            }
                            if let Some(value) = page.properties.get(&property.id) {
                                let text = value.value.display_text();
                                if !text.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}: {text}",
                                            property.name
                                        ))
                                        .size(metrics::FONT_CAPTION)
                                        .color(palette.muted),
                                    );
                                }
                            }
                        }
                    });
                ui.add_space(metrics::SPACE_12);
            }
        });
        ui.add_space(metrics::SPACE_12);
    }
}

fn render_chart(ui: &mut egui::Ui, database: &DatabaseView, width: f32, palette: &Palette) {
    let groups = if database.groups.is_empty() {
        database
            .rows
            .iter()
            .map(|row| (row.title.clone(), 1usize))
            .collect::<Vec<_>>()
    } else {
        database
            .groups
            .iter()
            .map(|group| (group.name.clone(), group.pages.len()))
            .collect::<Vec<_>>()
    };
    if groups.is_empty() {
        ui.label(
            egui::RichText::new("No chart data")
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
        return;
    }
    let max = groups.iter().map(|(_, count)| *count).max().unwrap_or(1).max(1) as f32;
    let label_width = 140.0;
    let bar_width = (width - label_width - 60.0).max(40.0);
    for (label, count) in groups {
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(label_width, 22.0),
                egui::Label::new(egui::RichText::new(&label).size(metrics::FONT_CAPTION)),
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, 16.0), egui::Sense::hover());
            let filled = bar_width * (count as f32 / max);
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(filled, 16.0)),
                CornerRadius::same(metrics::ICON_RADIUS),
                palette.accent,
            );
            ui.label(
                egui::RichText::new(count.to_string())
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
            );
        });
    }
}

fn render_list(ui: &mut egui::Ui, database: &DatabaseView, palette: &Palette) {
    if database.rows.is_empty() {
        ui.label(
            egui::RichText::new("No rows yet").size(metrics::FONT_CAPTION).color(palette.muted),
        );
        return;
    }
    for row in &database.rows {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&row.title).color(palette.text));
        });
    }
}
