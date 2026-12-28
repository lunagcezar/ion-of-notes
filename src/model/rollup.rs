//! Rollup evaluation over relation targets (spec 583).
//!
//! A rollup follows a relation property on the current row, reads one property
//! on each related row and aggregates it. Only a fixed set of deterministic
//! functions is supported; cycles through rollup properties resolve to
//! `RollupResult::Unsupported`.

use super::database::DataSource;
use super::decimal::Decimal;
use super::page::Page;
use super::property::{
    DateValue, PageProperty, PropertyConfig, PropertyType, PropertyValue, RollupResult,
    value_as_string, value_is_empty,
};
use super::workspace::Workspace;

fn numeric_value(value: &PropertyValue) -> Option<Decimal> {
    match value {
        PropertyValue::Number(number) => *number,
        PropertyValue::Formula(super::property::FormulaResult::Number(number)) => *number,
        PropertyValue::Rollup(RollupResult::Number(number)) => *number,
        PropertyValue::UniqueId { number, .. } => i64::try_from(*number).ok().map(Decimal::from),
        PropertyValue::Title(_) | PropertyValue::RichText(_) => None,
        _ => None,
    }
}

fn date_value(value: &PropertyValue) -> Option<DateValue> {
    match value {
        PropertyValue::Date(Some(date)) => Some(date.clone()),
        PropertyValue::Formula(super::property::FormulaResult::Date(date)) => date.clone(),
        PropertyValue::Rollup(RollupResult::Date(date)) => date.clone(),
        _ => None,
    }
}

fn find_property<'a>(
    data_source: &'a DataSource,
    key: &str,
) -> Option<&'a super::property::Property> {
    super::property::resolve_property(data_source, key)
}

/// Evaluate one rollup configuration for a row. Returns `None` for invalid,
/// cyclic or unsupported rollups.
pub(super) fn evaluate(
    workspace: &Workspace,
    data_source: &DataSource,
    row: &Page,
    relation_property_id: &str,
    rollup_property_id: &str,
    function: &str,
    current_property_id: &str,
) -> Option<RollupResult> {
    let mut stack = Vec::new();
    evaluate_with_stack(
        workspace,
        data_source,
        row,
        relation_property_id,
        rollup_property_id,
        function,
        current_property_id,
        &mut stack,
    )
}

#[allow(clippy::too_many_arguments)]
fn evaluate_with_stack(
    workspace: &Workspace,
    data_source: &DataSource,
    row: &Page,
    relation_property_id: &str,
    rollup_property_id: &str,
    function: &str,
    current_property_id: &str,
    stack: &mut Vec<String>,
) -> Option<RollupResult> {
    let stack_key = format!("{}:{}:{current_property_id}", data_source.id, row.id);
    if stack.contains(&stack_key) {
        return None;
    }
    stack.push(stack_key);

    let result = (|| {
        let relation_property = find_property(data_source, relation_property_id)?;
        let PropertyConfig::Relation {
            data_source_id: target_source_id,
            ..
        } = &relation_property.config
        else {
            return None;
        };
        let target_source = workspace.data_source(target_source_id)?;
        let target_property = if rollup_property_id.trim().is_empty() {
            None
        } else {
            Some(find_property(target_source, rollup_property_id)?)
        };
        let related_ids: Vec<String> = row
            .properties
            .get(&relation_property.id)
            .map(|property| match &property.value {
                PropertyValue::Relation(targets) => {
                    targets.iter().map(|target| target.id.clone()).collect()
                }
                _ => Vec::new(),
            })
            .unwrap_or_default();

        let mut values: Vec<PropertyValue> = Vec::new();
        for target_id in &related_ids {
            let Some(target_row) = target_source.rows.iter().find(|row| &row.id == target_id)
            else {
                continue;
            };
            let Some(target_property) = target_property.as_ref() else {
                continue;
            };
            if target_property.r#type == PropertyType::Rollup {
                let PropertyConfig::Rollup {
                    relation_property_id,
                    rollup_property_id,
                    function,
                } = target_property.config.clone()
                else {
                    continue;
                };
                let nested = evaluate_with_stack(
                    workspace,
                    target_source,
                    target_row,
                    &relation_property_id,
                    &rollup_property_id,
                    &function,
                    &target_property.id,
                    stack,
                )?;
                values.push(match nested {
                    RollupResult::Number(number) => {
                        PropertyValue::Rollup(RollupResult::Number(number))
                    }
                    RollupResult::Date(date) => PropertyValue::Rollup(RollupResult::Date(date)),
                    RollupResult::Array(items) => PropertyValue::Rollup(RollupResult::Array(items)),
                    RollupResult::Unsupported => PropertyValue::Rollup(RollupResult::Unsupported),
                });
            } else {
                let value = target_row
                    .properties
                    .get(&target_property.id)
                    .map(|property: &PageProperty| property.value.clone())
                    .unwrap_or_else(|| PropertyValue::clear(target_property.r#type));
                values.push(value);
            }
        }

        match function.to_ascii_lowercase().as_str() {
            "count" => {
                let count = if target_property.is_some() {
                    values.iter().filter(|value| !value_is_empty(value)).count()
                } else {
                    related_ids.len()
                };
                Some(RollupResult::Number(Some(Decimal::from(count as i64))))
            }
            "count_empty" => {
                let count = values.iter().filter(|value| value_is_empty(value)).count();
                Some(RollupResult::Number(Some(Decimal::from(count as i64))))
            }
            "sum" => {
                let mut total = Decimal::ZERO;
                for value in &values {
                    if value_is_empty(value) {
                        continue;
                    }
                    total = total.checked_add(numeric_value(value)?)?;
                }
                Some(RollupResult::Number(Some(total)))
            }
            "average" | "avg" | "mean" => {
                let numbers: Vec<Decimal> = values
                    .iter()
                    .filter(|value| !value_is_empty(value))
                    .map(numeric_value)
                    .collect::<Option<Vec<_>>>()?;
                if numbers.is_empty() {
                    return Some(RollupResult::Number(None));
                }
                let mut total = Decimal::ZERO;
                for number in &numbers {
                    total = total.checked_add(*number)?;
                }
                let count = Decimal::from(numbers.len() as i64);
                Some(RollupResult::Number(Some(total.checked_div(count)?)))
            }
            "min" | "max" => {
                let numbers: Vec<Decimal> = values
                    .iter()
                    .filter(|value| !value_is_empty(value))
                    .map(numeric_value)
                    .collect::<Option<Vec<_>>>()?;
                if !numbers.is_empty() {
                    let mut result = numbers[0];
                    for number in &numbers[1..] {
                        result = if function.eq_ignore_ascii_case("min") {
                            result.min(*number)
                        } else {
                            result.max(*number)
                        };
                    }
                    return Some(RollupResult::Number(Some(result)));
                }
                let dates: Vec<DateValue> = values
                    .iter()
                    .filter(|value| !value_is_empty(value))
                    .map(date_value)
                    .collect::<Option<Vec<_>>>()?;
                if dates.is_empty() {
                    return Some(RollupResult::Number(None));
                }
                let mut result = dates[0].clone();
                for date in &dates[1..] {
                    let replace = if function.eq_ignore_ascii_case("min") {
                        date.start < result.start
                    } else {
                        date.start > result.start
                    };
                    if replace {
                        result = date.clone();
                    }
                }
                Some(RollupResult::Date(Some(result)))
            }
            "show_original" | "original" | "first" => {
                let selected: Vec<PropertyValue> = match function.to_ascii_lowercase().as_str() {
                    "show_original" => values,
                    "original" => values,
                    _ => values.into_iter().take(1).collect(),
                };
                Some(RollupResult::Array(selected))
            }
            _ => Some(RollupResult::Unsupported),
        }
    })();

    stack.pop();
    if result == Some(RollupResult::Unsupported) {
        None
    } else {
        result
    }
}

/// Render a rollup result for compact text surfaces.
pub fn rollup_result_text(result: &RollupResult) -> String {
    match result {
        RollupResult::Number(number) => number.map(|number| number.to_string()).unwrap_or_default(),
        RollupResult::Date(date) => date
            .as_ref()
            .map(|date| date.start.clone())
            .unwrap_or_default(),
        RollupResult::Array(values) => values
            .iter()
            .map(value_as_string)
            .collect::<Vec<_>>()
            .join(", "),
        RollupResult::Unsupported => String::new(),
    }
}

// Keep DateValue referenced in code paths that extract date rollups.
#[allow(dead_code)]
fn _date_type(_: DateValue) {}
