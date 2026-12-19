//! Saved views, filters, sorts and grouped query evaluation.

use std::cmp::Ordering;

use super::database::DataSource;
use super::page::Page;
use super::property::{
    PropertyValue, property_value, value_as_number, value_as_string, value_is_empty,
};

pub use super::dto::view::{
    Filter, Sort, SortDirection, View, ViewConfig, ViewGroup, ViewInput, ViewQueryInput,
    ViewQueryResult, ViewType,
};
pub(super) fn matches_filter(data_source: &DataSource, row: &Page, filter: &Filter) -> bool {
    match filter {
        Filter::And { filters } => filters
            .iter()
            .all(|filter| matches_filter(data_source, row, filter)),
        Filter::Or { filters } => filters
            .iter()
            .any(|filter| matches_filter(data_source, row, filter)),
        Filter::Equals { property, value } => property_value(data_source, row, property)
            .is_some_and(|actual| value_as_string(actual).eq_ignore_ascii_case(value)),
        Filter::NotEquals { property, value } => property_value(data_source, row, property)
            .is_none_or(|actual| !value_as_string(actual).eq_ignore_ascii_case(value)),
        Filter::Contains { property, value } => property_value(data_source, row, property)
            .is_some_and(|actual| {
                value_as_string(actual)
                    .to_lowercase()
                    .contains(&value.to_lowercase())
            }),
        Filter::IsEmpty { property } => {
            property_value(data_source, row, property).is_none_or(value_is_empty)
        }
        Filter::IsNotEmpty { property } => {
            property_value(data_source, row, property).is_some_and(|actual| !value_is_empty(actual))
        }
        Filter::GreaterThan { property, value } => property_value(data_source, row, property)
            .and_then(value_as_number)
            .is_some_and(|number| number > *value),
        Filter::LessThan { property, value } => property_value(data_source, row, property)
            .and_then(value_as_number)
            .is_some_and(|number| number < *value),
        Filter::Checked { property, value } => property_value(data_source, row, property)
            .is_some_and(
                |actual| matches!(actual, PropertyValue::Checkbox(checked) if checked == value),
            ),
    }
}

pub(super) fn compare_pages(
    data_source: &DataSource,
    a: &Page,
    b: &Page,
    sorts: &[Sort],
) -> Ordering {
    for sort in sorts {
        let left = property_value(data_source, a, &sort.property);
        let right = property_value(data_source, b, &sort.property);
        let ordering = match (left, right) {
            (Some(left), Some(right)) => match (value_as_number(left), value_as_number(right)) {
                (Some(left), Some(right)) => left.cmp(&right),
                _ => value_as_string(left).cmp(&value_as_string(right)),
            },
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        let ordering = match sort.direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    Ordering::Equal
}
