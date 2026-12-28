//! Saved view, filter, sort and grouped-query wire shapes (spec-376).

use serde::{Deserialize, Serialize};

use super::super::page::Page;
use super::super::decimal::Decimal;
use super::super::user::UserRef;
use super::block::ParentDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ViewType {
    #[default]
    Table,
    Board,
    Calendar,
    List,
    Gallery,
    Timeline,
    Form,
    Chart,
    Map,
    Dashboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sort {
    pub property: String,
    pub direction: SortDirection,
}

impl Sort {
    pub fn new(property: impl Into<String>, direction: SortDirection) -> Self {
        Self {
            property: property.into(),
            direction,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operator", rename_all = "snake_case")]
pub enum Filter {
    And { filters: Vec<Filter> },
    Or { filters: Vec<Filter> },
    Equals { property: String, value: String },
    NotEquals { property: String, value: String },
    Contains { property: String, value: String },
    IsEmpty { property: String },
    IsNotEmpty { property: String },
    GreaterThan { property: String, value: Decimal },
    LessThan { property: String, value: Decimal },
    Checked { property: String, value: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewConfig {
    #[default]
    Table,
    Board {
        group_by: String,
    },
    Calendar {
        date_property: String,
    },
    List,
    Gallery {
        cover_property: String,
    },
    Timeline {
        date_property: String,
    },
    Chart {
        x_property: String,
        y_property: String,
        chart_type: String,
    },
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub id: String,
    pub parent: ParentDto,
    #[serde(default)]
    pub data_source_id: Option<String>,
    pub name: String,
    pub r#type: ViewType,
    #[serde(default)]
    pub filter: Option<Filter>,
    #[serde(default)]
    pub sorts: Option<Vec<Sort>>,
    #[serde(default)]
    pub configuration: Option<ViewConfig>,
    #[serde(default)]
    pub created_time: String,
    #[serde(default)]
    pub created_by: Option<UserRef>,
    #[serde(default)]
    pub last_edited_time: String,
    #[serde(default)]
    pub last_edited_by: Option<UserRef>,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub data_source_id: Option<String>,
    #[serde(default)]
    pub r#type: ViewType,
    #[serde(default)]
    pub filter: Option<Filter>,
    #[serde(default)]
    pub sorts: Option<Vec<Sort>>,
    #[serde(default)]
    pub configuration: Option<ViewConfig>,
}

impl Default for ViewInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            data_source_id: None,
            r#type: ViewType::Table,
            filter: None,
            sorts: None,
            configuration: Some(ViewConfig::Table),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ViewQueryInput {
    #[serde(default)]
    pub filter: Option<Filter>,
    #[serde(default)]
    pub sorts: Option<Vec<Sort>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewGroup {
    pub id: String,
    pub name: String,
    pub color: String,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewQueryResult {
    pub view_id: String,
    pub r#type: ViewType,
    pub groups: Vec<ViewGroup>,
    pub pages: Vec<Page>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
}

impl ViewQueryResult {
    pub fn new(
        view: &View,
        groups: Vec<ViewGroup>,
        pages: Vec<Page>,
        has_more: bool,
        next_cursor: Option<String>,
    ) -> Self {
        Self {
            view_id: view.id.clone(),
            r#type: view.r#type,
            groups,
            pages,
            has_more,
            next_cursor,
        }
    }
}
