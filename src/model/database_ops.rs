//! Pure typed-database editing operations (specs 578-583).
//!
//! The desktop collects commands from its renderer and applies them here;
//! remote callers reach the same data through the v2 API. Keeping the schema,
//! row and cell transitions in the domain layer avoids duplicating rules in
//! egui code and keeps every mutation testable through public interfaces.

use std::collections::BTreeMap;

use uuid::Uuid;

use super::database::DataSource;
use super::page::Page;
use super::property::{
    OptionRef, PageProperty, PageRef, Property, PropertyConfig, PropertyType, PropertyValue,
    SelectOption, value_as_string,
};
use super::rich_text::RichText;
use super::view::{View, ViewConfig, ViewType};
use super::workspace::Workspace;
use super::{now_iso, now_label};

const OPTION_COLORS: [&str; 8] = [
    "gray", "blue", "green", "yellow", "red", "purple", "pink", "orange",
];

fn default_config(kind: PropertyType) -> PropertyConfig {
    match kind {
        PropertyType::Number => PropertyConfig::Number {
            format: "number".to_string(),
        },
        PropertyType::Select => PropertyConfig::Select { options: Vec::new() },
        PropertyType::MultiSelect => PropertyConfig::MultiSelect { options: Vec::new() },
        PropertyType::Status => PropertyConfig::Status {
            default_option: None,
            options: Vec::new(),
            groups: Vec::new(),
        },
        PropertyType::Relation => PropertyConfig::Relation {
            data_source_id: String::new(),
            single_property: false,
        },
        PropertyType::Formula => PropertyConfig::Formula {
            expression: String::new(),
        },
        PropertyType::Rollup => PropertyConfig::Rollup {
            relation_property_id: String::new(),
            rollup_property_id: String::new(),
            function: "count".to_string(),
        },
        _ => PropertyConfig::None,
    }
}

fn property_by_id<'a>(
    properties: &'a BTreeMap<String, Property>,
    key: &str,
) -> Option<(&'a String, &'a Property)> {
    properties
        .iter()
        .find(|(id, property)| id.as_str() == key || property.id == key)
}

fn default_value(kind: PropertyType, title: &str) -> PropertyValue {
    match kind {
        PropertyType::Title => PropertyValue::Title(vec![RichText::text(title)]),
        _ => PropertyValue::clear(kind),
    }
}

fn option_color(index: usize) -> String {
    OPTION_COLORS[index % OPTION_COLORS.len()].to_string()
}

impl Workspace {
    /// Add a typed property to a data source, initializing every row with an
    /// empty value of that type. Returns `None` when the data source is
    /// missing, the name is blank, or a second title property is requested.
    pub fn add_data_source_property(
        &mut self,
        data_source_id: &str,
        name: &str,
        kind: PropertyType,
    ) -> Option<Property> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let data_source = self.data_source_mut(data_source_id)?;
        if kind == PropertyType::Title
            && data_source
                .properties
                .values()
                .any(|property| property.r#type == PropertyType::Title)
        {
            return None;
        }
        let id = format!("prop-{}", Uuid::new_v4());
        let property = Property::new(id.clone(), name, kind, default_config(kind));
        for row in &mut data_source.rows {
            let value = default_value(kind, &row.title);
            row.properties
                .insert(id.clone(), PageProperty::new(id.clone(), kind, value));
        }
        data_source.properties.insert(id.clone(), property.clone());
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        Some(property)
    }

    /// Rename a property while keeping its id, type and values.
    pub fn rename_data_source_property(
        &mut self,
        data_source_id: &str,
        property_id: &str,
        name: &str,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(data_source) = self.data_source_mut(data_source_id) else {
            return false;
        };
        let Some((_, property)) = data_source
            .properties
            .iter_mut()
            .find(|(id, property)| id.as_str() == property_id || property.id == property_id)
        else {
            return false;
        };
        property.name = name.to_string();
        data_source.last_edited_time = now_iso();
        true
    }

    /// Remove a non-title property and its values from every row.
    pub fn delete_data_source_property(
        &mut self,
        data_source_id: &str,
        property_id: &str,
    ) -> bool {
        let Some(data_source) = self.data_source_mut(data_source_id) else {
            return false;
        };
        let Some((key, property)) = property_by_id(&data_source.properties, property_id) else {
            return false;
        };
        let key = key.clone();
        let property = property.clone();
        if property.r#type == PropertyType::Title {
            return false;
        }
        data_source.properties.remove(&key);
        for row in &mut data_source.rows {
            row.properties
                .retain(|id, value| id != &key && property.id != *id && property.id != value.id);
        }
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        true
    }

    /// Add a select/status option to a property and return the canonical
    /// option reference. Duplicate names return the existing option.
    pub fn add_property_option(
        &mut self,
        data_source_id: &str,
        property_id: &str,
        name: &str,
    ) -> Option<OptionRef> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let data_source = self.data_source_mut(data_source_id)?;
        let (_, property) = data_source
            .properties
            .iter_mut()
            .find(|(id, property)| id.as_str() == property_id || property.id == property_id)?;
        let options = match &mut property.config {
            PropertyConfig::Select { options }
            | PropertyConfig::MultiSelect { options }
            | PropertyConfig::Status { options, .. } => options,
            _ => return None,
        };
        if let Some(existing) = options
            .iter()
            .find(|option| option.name.eq_ignore_ascii_case(name))
        {
            return Some(OptionRef {
                id: existing.id.clone(),
                name: existing.name.clone(),
                color: existing.color.clone(),
            });
        }
        let option = SelectOption::new(
            format!("opt-{}", Uuid::new_v4()),
            name,
            option_color(options.len()),
        );
        let reference = OptionRef {
            id: option.id.clone(),
            name: option.name.clone(),
            color: option.color.clone(),
        };
        options.push(option);
        data_source.last_edited_time = now_iso();
        Some(reference)
    }

    /// Set one typed cell value on a data-source row. The property's canonical
    /// id is used even when the caller supplied its key.
    pub fn set_database_cell(
        &mut self,
        row_id: &str,
        property_id: &str,
        value: PropertyValue,
    ) -> bool {
        let Some(data_source_index) = self
            .data_sources
            .iter()
            .position(|source| source.rows.iter().any(|row| row.id == row_id))
        else {
            return false;
        };
        let data_source = &mut self.data_sources[data_source_index];
        let Some((_, property)) = property_by_id(&data_source.properties, property_id) else {
            return false;
        };
        let property = property.clone();
        let Some(row) = data_source.rows.iter_mut().find(|row| row.id == row_id) else {
            return false;
        };
        if property.r#type == PropertyType::Title {
            row.title = value_as_string(&value);
        }
        row.properties.insert(
            property.id.clone(),
            PageProperty::new(property.id, property.r#type, value),
        );
        row.updated_at = now_iso();
        data_source.last_edited_time = now_label();
        self.recompute_database_formulas();
        true
    }

    /// Append a new row page initialized from the data source schema.
    pub fn add_database_row(&mut self, data_source_id: &str) -> Option<Page> {
        let data_source = self.data_source_mut(data_source_id)?;
        let row_id = format!("row-{}", Uuid::new_v4());
        let title = "New row".to_string();
        let mut row = Page::new(row_id.clone(), title.clone(), "");
        row.blocks.clear();
        row.data_source_id = Some(data_source_id.to_string());
        let now = now_iso();
        row.created_by = String::new();
        row.updated_at = now.clone();
        for property in data_source.properties.values() {
            let value = if property.r#type == PropertyType::Title {
                PropertyValue::Title(vec![RichText::text(&title)])
            } else if property.r#type == PropertyType::Status {
                match &property.config {
                    PropertyConfig::Status {
                        default_option: Some(default),
                        options,
                        ..
                    } => options
                        .iter()
                        .find(|option| option.name == *default || option.id == *default)
                        .map(|option| {
                            PropertyValue::Status(Some(OptionRef {
                                id: option.id.clone(),
                                name: option.name.clone(),
                                color: option.color.clone(),
                            }))
                        })
                        .unwrap_or_else(|| PropertyValue::clear(PropertyType::Status)),
                    _ => PropertyValue::clear(PropertyType::Status),
                }
            } else if property.r#type == PropertyType::Select {
                match &property.config {
                    PropertyConfig::Select { options } => {
                        options.first().map_or_else(
                            || PropertyValue::clear(PropertyType::Select),
                            |option| {
                                PropertyValue::Select(Some(OptionRef {
                                    id: option.id.clone(),
                                    name: option.name.clone(),
                                    color: option.color.clone(),
                                }))
                            },
                        )
                    }
                    _ => PropertyValue::clear(PropertyType::Select),
                }
            } else {
                PropertyValue::clear(property.r#type)
            };
            row.properties.insert(
                property.id.clone(),
                PageProperty::new(property.id.clone(), property.r#type, value),
            );
        }
        data_source.rows.push(row.clone());
        data_source.last_edited_time = now;
        self.recompute_database_formulas();
        Some(row)
    }

    /// Add a persisted view for a data source. Board views group by the first
    /// status/select property; calendar views use the first date property.
    pub fn add_database_view(&mut self, data_source_id: &str, kind: ViewType) -> Option<View> {
        let data_source = self.data_source(data_source_id)?.clone();
        let now = now_iso();
        let configuration = match kind {
            ViewType::Table => ViewConfig::Table,
            ViewType::Board => {
                let property = data_source.properties.values().find(|property| {
                    matches!(property.r#type, PropertyType::Status | PropertyType::Select)
                })?;
                ViewConfig::Board {
                    group_by: property.id.clone(),
                }
            }
            ViewType::Calendar => {
                let property = data_source
                    .properties
                    .values()
                    .find(|property| property.r#type == PropertyType::Date)?;
                ViewConfig::Calendar {
                    date_property: property.id.clone(),
                }
            }
            ViewType::List => ViewConfig::List,
            ViewType::Gallery => {
                let cover = data_source
                    .properties
                    .values()
                    .find(|property| {
                        matches!(property.r#type, PropertyType::Files | PropertyType::Url)
                    })
                    .map(|property| property.id.clone())
                    .unwrap_or_default();
                ViewConfig::Gallery {
                    cover_property: cover,
                }
            }
            ViewType::Timeline => {
                let property = data_source
                    .properties
                    .values()
                    .find(|property| property.r#type == PropertyType::Date)?;
                ViewConfig::Timeline {
                    date_property: property.id.clone(),
                }
            }
            ViewType::Chart => {
                let x_property = data_source
                    .properties
                    .values()
                    .find(|property| {
                        matches!(
                            property.r#type,
                            PropertyType::Select
                                | PropertyType::Status
                                | PropertyType::Date
                                | PropertyType::Checkbox
                        )
                    })
                    .or_else(|| data_source.properties.values().next())?
                    .id
                    .clone();
                let y_property = data_source
                    .properties
                    .values()
                    .find(|property| property.r#type == PropertyType::Number)?
                    .id
                    .clone();
                ViewConfig::Chart {
                    x_property,
                    y_property,
                    chart_type: "bar".to_string(),
                }
            }
            _ => return None,
        };
        let name = match kind {
            ViewType::Table => "Table",
            ViewType::Board => "Board",
            ViewType::Calendar => "Calendar",
            ViewType::List => "List",
            ViewType::Gallery => "Gallery",
            ViewType::Timeline => "Timeline",
            ViewType::Chart => "Chart",
            _ => "View",
        };
        let view = View {
            id: format!("view-{}", Uuid::new_v4()),
            parent: data_source.parent.clone(),
            data_source_id: Some(data_source_id.to_string()),
            name: name.to_string(),
            r#type: kind,
            filter: None,
            sorts: None,
            configuration: Some(configuration),
            created_time: now.clone(),
            created_by: None,
            last_edited_time: now,
            last_edited_by: None,
            url: String::new(),
        };
        self.views.push(view.clone());
        Some(view)
    }

    /// Add a relation property pointing at another data source. The target must
    /// exist; the source data source must exist and have a non-empty name.
    pub fn add_relation_property(
        &mut self,
        data_source_id: &str,
        name: &str,
        target_data_source_id: &str,
        single_property: bool,
    ) -> Option<Property> {
        if !self.data_sources.iter().any(|source| {
            source.id == target_data_source_id && !source.in_trash
        }) {
            return None;
        }
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let data_source = self.data_source_mut(data_source_id)?;
        let id = format!("prop-{}", Uuid::new_v4());
        let property = Property::new(
            id.clone(),
            name,
            PropertyType::Relation,
            PropertyConfig::Relation {
                data_source_id: target_data_source_id.to_string(),
                single_property,
            },
        );
        for row in &mut data_source.rows {
            row.properties.insert(
                id.clone(),
                PageProperty::new(
                    id.clone(),
                    PropertyType::Relation,
                    PropertyValue::Relation(Vec::new()),
                ),
            );
        }
        data_source.properties.insert(id, property.clone());
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        Some(property)
    }

    /// Replace the relation targets of a row, validating target existence and
    /// the single/multi cardinality declared by the property configuration.
    pub fn set_relation_cell(
        &mut self,
        row_id: &str,
        property_id: &str,
        target_row_ids: &[String],
    ) -> bool {
        let Some(data_source) = self
            .data_sources
            .iter()
            .find(|source| source.rows.iter().any(|row| row.id == row_id))
            .cloned()
        else {
            return false;
        };
        let Some(property) = data_source
            .properties
            .values()
            .find(|property| property.id == property_id)
            .cloned()
        else {
            return false;
        };
        let PropertyConfig::Relation {
            data_source_id: target_data_source_id,
            single_property,
        } = property.config.clone()
        else {
            return false;
        };
        if single_property && target_row_ids.len() > 1 {
            return false;
        }
        let Some(target_source) = self.data_source(&target_data_source_id) else {
            return false;
        };
        let mut seen = std::collections::BTreeSet::new();
        let mut targets = Vec::new();
        for target_id in target_row_ids {
            if !seen.insert(target_id.clone())
                || !target_source.rows.iter().any(|row| row.id == *target_id)
            {
                return false;
            }
            targets.push(PageRef {
                id: target_id.clone(),
            });
        }
        self.set_database_cell(
            row_id,
            &property.id,
            PropertyValue::Relation(targets),
        )
    }

    /// Resolve the data source a relation property points at.
    pub fn relation_targets(
        &self,
        data_source_id: &str,
        property_id: &str,
    ) -> Option<&DataSource> {
        let source = self.data_source(data_source_id)?;
        let property = source
            .properties
            .values()
            .find(|property| property.id == property_id)?;
        let PropertyConfig::Relation { data_source_id, .. } = &property.config else {
            return None;
        };
        self.data_source(data_source_id)
    }

    /// Rows and properties that link to `target_row_id`.
    pub fn relation_backlinks(&self, target_row_id: &str) -> Vec<(String, String)> {
        let mut links = Vec::new();
        for source in &self.data_sources {
            for row in &source.rows {
                for property in source.properties.values() {
                    let PropertyConfig::Relation { .. } = property.config else {
                        continue;
                    };
                    if row
                        .properties
                        .get(&property.id)
                        .is_some_and(|value| {
                            matches!(
                                &value.value,
                                PropertyValue::Relation(targets)
                                    if targets.iter().any(|target| target.id == target_row_id)
                            )
                        })
                    {
                        links.push((row.id.clone(), property.id.clone()));
                    }
                }
            }
        }
        links
    }

    /// Set a formula property's expression and recompute affected rows.
    pub fn set_formula_expression(
        &mut self,
        data_source_id: &str,
        property_id: &str,
        expression: &str,
    ) -> bool {
        let Some(data_source) = self.data_source_mut(data_source_id) else {
            return false;
        };
        let Some(property) = data_source
            .properties
            .values_mut()
            .find(|property| property.id == property_id)
        else {
            return false;
        };
        if property.r#type != PropertyType::Formula {
            return false;
        }
        property.config = PropertyConfig::Formula {
            expression: expression.to_string(),
        };
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        true
    }

    /// Add a rollup property over a relation property and recompute rows.
    pub fn add_rollup_property(
        &mut self,
        data_source_id: &str,
        name: &str,
        relation_property_id: &str,
        rollup_property_id: &str,
        function: &str,
    ) -> Option<Property> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let source = self.data_source(data_source_id)?.clone();
        let relation = source
            .properties
            .values()
            .find(|property| property.id == relation_property_id || property.name == relation_property_id)?;
        if relation.r#type != PropertyType::Relation {
            return None;
        }
        let PropertyConfig::Relation {
            data_source_id: target_source_id,
            ..
        } = relation.config.clone()
        else {
            return None;
        };
        if !rollup_property_id.trim().is_empty() {
            let target = self.data_source(&target_source_id)?;
            super::property::resolve_property(target, rollup_property_id)?;
        }
        let id = format!("prop-{}", Uuid::new_v4());
        let property = Property::new(
            id.clone(),
            name,
            PropertyType::Rollup,
            PropertyConfig::Rollup {
                relation_property_id: relation.id.clone(),
                rollup_property_id: rollup_property_id.to_string(),
                function: if function.trim().is_empty() {
                    "count".to_string()
                } else {
                    function.trim().to_string()
                },
            },
        );
        let data_source = self.data_source_mut(data_source_id)?;
        for row in &mut data_source.rows {
            row.properties.insert(
                id.clone(),
                PageProperty::new(
                    id.clone(),
                    PropertyType::Rollup,
                    PropertyValue::Rollup(super::property::RollupResult::Unsupported),
                ),
            );
        }
        data_source.properties.insert(id, property.clone());
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        Some(property)
    }

    /// Replace a rollup property's configuration and recompute rows.
    pub fn set_rollup_config(
        &mut self,
        data_source_id: &str,
        property_id: &str,
        relation_property_id: &str,
        rollup_property_id: &str,
        function: &str,
    ) -> bool {
        let Some(data_source) = self.data_source_mut(data_source_id) else {
            return false;
        };
        let Some(property) = data_source
            .properties
            .values_mut()
            .find(|property| property.id == property_id)
        else {
            return false;
        };
        if property.r#type != PropertyType::Rollup {
            return false;
        }
        property.config = PropertyConfig::Rollup {
            relation_property_id: relation_property_id.to_string(),
            rollup_property_id: rollup_property_id.to_string(),
            function: if function.trim().is_empty() {
                "count".to_string()
            } else {
                function.trim().to_string()
            },
        };
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        true
    }

    /// Recompute rollup and formula property values for every data-source row,
    /// detecting cycles and clearing invalid expressions to `Unsupported`.
    pub fn recompute_database_formulas(&mut self) {
        // Pass 1: rollups over existing row values.
        self.recompute_rollup_pass();
        // Pass 2: formulas (which may read rollup values).
        for index in 0..self.data_sources.len() {
            let source = self.data_sources[index].clone();
            let formula_properties: Vec<Property> = source
                .properties
                .values()
                .filter(|property| property.r#type == PropertyType::Formula)
                .cloned()
                .collect();
            if formula_properties.is_empty() {
                continue;
            }
            let mut updates: Vec<(usize, String, PropertyValue)> = Vec::new();
            for (row_index, row) in source.rows.iter().enumerate() {
                for property in &formula_properties {
                    let result = super::formula::evaluate_property(&source, row, &property.id)
                        .unwrap_or(super::property::FormulaResult::Unsupported);
                    updates.push((
                        row_index,
                        property.id.clone(),
                        PropertyValue::Formula(result),
                    ));
                }
            }
            for (row_index, property_id, value) in updates {
                if let Some(row) = self.data_sources[index].rows.get_mut(row_index) {
                    row.properties.insert(
                        property_id.clone(),
                        PageProperty::new(property_id, PropertyType::Formula, value),
                    );
                }
            }
        }
        // Pass 3: rollups over formulas that changed in pass 2.
        self.recompute_rollup_pass();
    }

    fn recompute_rollup_pass(&mut self) {
        let updates = {
            let workspace: &Workspace = self;
            let mut updates: Vec<(usize, usize, String, PropertyValue)> = Vec::new();
            for (source_index, source) in workspace.data_sources.iter().enumerate() {
                let rollup_properties: Vec<Property> = source
                    .properties
                    .values()
                    .filter(|property| property.r#type == PropertyType::Rollup)
                    .cloned()
                    .collect();
                if rollup_properties.is_empty() {
                    continue;
                }
                for (row_index, row) in source.rows.iter().enumerate() {
                    for property in &rollup_properties {
                        let PropertyConfig::Rollup {
                            relation_property_id,
                            rollup_property_id,
                            function,
                        } = &property.config
                        else {
                            continue;
                        };
                        let result = super::rollup::evaluate(
                            workspace,
                            source,
                            row,
                            relation_property_id,
                            rollup_property_id,
                            function,
                            &property.id,
                        )
                        .unwrap_or(super::property::RollupResult::Unsupported);
                        updates.push((
                            source_index,
                            row_index,
                            property.id.clone(),
                            PropertyValue::Rollup(result),
                        ));
                    }
                }
            }
            updates
        };
        for (source_index, row_index, property_id, value) in updates {
            if let Some(row) = self
                .data_sources
                .get_mut(source_index)
                .and_then(|source| source.rows.get_mut(row_index))
            {
                row.properties.insert(
                    property_id.clone(),
                    PageProperty::new(property_id, PropertyType::Rollup, value),
                );
            }
        }
    }

    /// Alias for callers that specifically recompute computed database values.
    pub fn recompute_database_values(&mut self) {
        self.recompute_database_formulas();
    }

    /// Delete a row page from its data source.
    pub fn delete_database_row(&mut self, data_source_id: &str, row_id: &str) -> bool {
        let Some(data_source) = self.data_source_mut(data_source_id) else {
            return false;
        };
        let before = data_source.rows.len();
        data_source.rows.retain(|row| row.id != row_id);
        if data_source.rows.len() == before {
            return false;
        }
        data_source.last_edited_time = now_iso();
        self.recompute_database_formulas();
        true
    }

}
