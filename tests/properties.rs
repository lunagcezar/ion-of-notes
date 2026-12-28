//! Page properties, data sources and property-item tests (spec-033).

mod common;

use common::{data, list_data, v2_request};
use ion_of_notes::client::Client;
use ion_of_notes::model::{
    DataSource, DataSourceInput, Database, DatabaseInput, DateValue, Decimal, OptionRef, Page,
    PagePropertiesInput, PageProperty, Property, PropertyConfig, PropertyType, PropertyValue,
    RichText, SelectOption, StatusGroup, Workspace,
};
use ion_of_notes::server::{ListResponse, Method, RequestTransport, WorkspaceServer};
use std::collections::BTreeMap;

fn status_property() -> Property {
    let options = vec![
        SelectOption::new("opt-not-started", "Not started", "gray"),
        SelectOption::new("opt-in-progress", "In progress", "blue"),
        SelectOption::new("opt-done", "Done", "green"),
    ];
    Property::new(
        "status",
        "Status",
        PropertyType::Status,
        PropertyConfig::Status {
            default_option: Some("Not started".to_string()),
            options,
            groups: vec![StatusGroup {
                id: "group-todo".to_string(),
                name: "To-do".to_string(),
                color: "gray".to_string(),
                option_ids: vec!["opt-not-started".to_string()],
            }],
        },
    )
}

#[test]
fn property_schema_roundtrips() {
    let property = status_property();
    let json = serde_json::to_string(&property).unwrap();
    let back: Property = serde_json::from_str(&json).unwrap();
    assert_eq!(back, property);
    assert_eq!(back.r#type, PropertyType::Status);

    let date = Property::new("due", "Due", PropertyType::Date, PropertyConfig::None);
    assert_eq!(
        serde_json::from_str::<Property>(&serde_json::to_string(&date).unwrap()).unwrap(),
        date
    );
}

#[test]
fn page_property_values_roundtrip() {
    let values = vec![
        PageProperty::new(
            "title",
            PropertyType::Title,
            PropertyValue::Title(vec![RichText::text("Task")]),
        ),
        PageProperty::new(
            "number",
            PropertyType::Number,
            PropertyValue::Number(Some(Decimal::from(8))),
        ),
        PageProperty::new(
            "select",
            PropertyType::Select,
            PropertyValue::Select(Some(OptionRef {
                id: "opt-done".to_string(),
                name: "Done".to_string(),
                color: "green".to_string(),
            })),
        ),
        PageProperty::new(
            "date",
            PropertyType::Date,
            PropertyValue::Date(Some(DateValue::new("2026-11-08"))),
        ),
        PageProperty::new(
            "checkbox",
            PropertyType::Checkbox,
            PropertyValue::Checkbox(true),
        ),
    ];
    for value in values {
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<PageProperty>(&json).unwrap(), value);
    }
}

#[test]
fn decimal_numbers_roundtrip_and_keep_exact_arithmetic() {
    let value = Decimal::parse("12.5").expect("decimal");
    assert_eq!(value.to_string(), "12.5");
    assert_eq!(Decimal::parse("12.50").map(|v| v.to_string()), Some("12.5".to_string()));
    assert_eq!(Decimal::parse("-0.125").map(|v| v.to_string()), Some("-0.125".to_string()));
    assert_eq!(Decimal::parse("not a number"), None);

    let sum = Decimal::parse("0.1")
        .unwrap()
        .checked_add(Decimal::parse("0.2").unwrap())
        .unwrap();
    assert_eq!(sum.to_string(), "0.3");
    let product = Decimal::parse("2.5")
        .unwrap()
        .checked_mul(Decimal::parse("4").unwrap())
        .unwrap();
    assert_eq!(product.to_string(), "10");
    let quotient = Decimal::parse("1")
        .unwrap()
        .checked_div(Decimal::parse("8").unwrap())
        .unwrap();
    assert_eq!(quotient.to_string(), "0.125");

    let property = PageProperty::new(
        "price",
        PropertyType::Number,
        PropertyValue::Number(Some(value)),
    );
    let json = serde_json::to_string(&property).unwrap();
    assert!(json.contains("12.5"), "decimal must serialize as a JSON number: {json}");
    let back: PageProperty = serde_json::from_str(&json).unwrap();
    assert_eq!(back, property);
    let from_json: PageProperty = serde_json::from_str(
        r#"{"id":"price","type":"number","value":{"Number":12.5}}"#,
    )
    .unwrap();
    assert_eq!(
        from_json.value,
        PropertyValue::Number(Some(Decimal::parse("12.5").unwrap()))
    );
}

#[test]
fn clear_rules_match_property_types() {
    assert_eq!(
        PropertyValue::clear(PropertyType::Title),
        PropertyValue::Title(Vec::new())
    );
    assert_eq!(
        PropertyValue::clear(PropertyType::Number),
        PropertyValue::Number(None)
    );
    assert_eq!(
        PropertyValue::clear(PropertyType::Checkbox),
        PropertyValue::Checkbox(false)
    );
    assert_eq!(
        PropertyValue::clear(PropertyType::MultiSelect),
        PropertyValue::MultiSelect(Vec::new())
    );
    assert_eq!(
        PropertyValue::clear(PropertyType::Relation),
        PropertyValue::Relation(Vec::new())
    );
    assert_eq!(
        PropertyValue::clear(PropertyType::Status),
        PropertyValue::Status(None)
    );
}

#[test]
fn default_data_source_migrates_table_rows() {
    let mut workspace = Workspace::seed("x");
    workspace.ensure_data_sources();

    let database = workspace.database("db-p-tasks").expect("tasks database");
    assert_eq!(database.data_sources.len(), 1);
    let data_source = workspace
        .data_source("ds-p-tasks")
        .expect("tasks data source");
    assert!(data_source.properties.contains_key("title"));
    assert!(data_source.properties.contains_key("status"));
    assert!(data_source.properties.contains_key("assignee"));
    assert!(data_source.properties.contains_key("due"));
    assert_eq!(data_source.rows.len(), 5);

    let row = &data_source.rows[0];
    assert_eq!(row.data_source_id.as_deref(), Some("ds-p-tasks"));
    assert_eq!(row.properties.len(), 4);
    assert_eq!(
        row.properties.get("title").map(|p| p.r#type),
        Some(PropertyType::Title)
    );

    let count = workspace.data_sources.len();
    workspace.ensure_data_sources();
    assert_eq!(workspace.data_sources.len(), count);
}

#[test]
fn typed_database_helpers_resolve_legacy_pages_and_preserve_values() {
    let mut workspace = Workspace::seed("x");
    workspace.ensure_data_sources();
    workspace.ensure_views();

    let database = workspace
        .database_for_page("p-tasks")
        .expect("legacy page database");
    assert_eq!(database.id, "db-p-tasks");
    let source = workspace
        .data_source_for_page("p-tasks")
        .expect("legacy page data source");
    assert_eq!(source.id, "ds-p-tasks");
    assert_eq!(source.rows.len(), 5);

    let in_progress = source
        .rows
        .iter()
        .find(|row| row.id == "row-r1")
        .expect("first migrated row");
    let status = in_progress
        .properties
        .get("status")
        .and_then(|property| match &property.value {
            PropertyValue::Status(Some(option)) => Some(option.name.as_str()),
            _ => None,
        });
    assert_eq!(status, Some("In progress"));
    let due = in_progress
        .properties
        .get("due")
        .and_then(|property| match &property.value {
            PropertyValue::Date(Some(date)) => Some(date.start.as_str()),
            _ => None,
        });
    assert_eq!(due, Some("Nov 06"));

    let json = serde_json::to_string(&workspace).unwrap();
    let back: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(
        back.data_source_for_page("p-tasks").map(|source| source.rows.len()),
        Some(5)
    );
}

#[test]
fn database_schema_rows_and_cells_are_editable_through_workspace() {
    let mut workspace = Workspace::seed("x");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    let data_source_id = "ds-p-tasks".to_string();

    let priority = workspace
        .add_data_source_property(&data_source_id, "Priority", PropertyType::Select)
        .expect("new property");
    assert_eq!(priority.name, "Priority");
    assert_eq!(priority.r#type, PropertyType::Select);
    assert!(
        workspace
            .add_data_source_property(&data_source_id, "Second title", PropertyType::Title)
            .is_none(),
        "a data source keeps one title property"
    );

    let option = workspace
        .add_property_option(&data_source_id, &priority.id, "High")
        .expect("select option");
    assert_eq!(option.name, "High");
    assert!(
        workspace
            .set_database_cell(
                "row-r1",
                &priority.id,
                PropertyValue::Select(Some(option.clone())),
            )
    );
    let row = workspace
        .data_source(&data_source_id)
        .and_then(|source| source.rows.iter().find(|row| row.id == "row-r1"))
        .expect("row");
    assert_eq!(
        row.properties.get(&priority.id).map(|property| &property.value),
        Some(&PropertyValue::Select(Some(option)))
    );

    assert!(
        workspace
            .rename_data_source_property(&data_source_id, &priority.id, "Impact")
    );
    assert!(
        workspace
            .data_source(&data_source_id)
            .unwrap()
            .properties
            .get(&priority.id)
            .is_some_and(|property| property.name == "Impact")
    );
    assert!(
        workspace.set_database_cell(
            "row-r1",
            "title",
            PropertyValue::Title(vec![RichText::text("Renamed task")]),
        )
    );
    let renamed = workspace
        .data_source(&data_source_id)
        .and_then(|source| source.rows.iter().find(|row| row.id == "row-r1"))
        .unwrap();
    assert_eq!(renamed.title, "Renamed task");

    let new_row = workspace
        .add_database_row(&data_source_id)
        .expect("new row");
    assert_eq!(new_row.id.starts_with("row-"), true);
    assert!(
        workspace
            .data_source(&data_source_id)
            .unwrap()
            .rows
            .iter()
            .any(|row| row.id == new_row.id)
    );
    assert!(workspace.delete_database_row(&data_source_id, &new_row.id));
    assert!(
        workspace
            .data_source(&data_source_id)
            .unwrap()
            .rows
            .iter()
            .all(|row| row.id != new_row.id)
    );
    assert!(workspace.delete_data_source_property(&data_source_id, &priority.id));
    assert!(
        workspace
            .data_source(&data_source_id)
            .unwrap()
            .properties
            .get(&priority.id)
            .is_none()
    );
    assert!(
        !workspace.delete_data_source_property(&data_source_id, "title"),
        "the title property cannot be removed"
    );
}

#[test]
fn relation_properties_link_rows_and_report_backlinks() {
    let mut workspace = Workspace::seed("x");
    workspace.ensure_data_sources();
    workspace.ensure_views();

    let relation = workspace
        .add_relation_property("ds-p-tasks", "Depends on", "ds-p-tasks", true)
        .expect("relation property");
    assert_eq!(relation.r#type, PropertyType::Relation);
    assert!(matches!(
        relation.config,
        PropertyConfig::Relation {
            ref data_source_id,
            single_property: true
        } if data_source_id == "ds-p-tasks"
    ));
    assert!(
        workspace
            .add_relation_property("ds-p-tasks", "Broken", "missing", false)
            .is_none()
    );

    assert!(workspace.set_relation_cell("row-r1", &relation.id, &["row-r2".to_string()]));
    let row = workspace
        .data_source("ds-p-tasks")
        .and_then(|source| source.rows.iter().find(|row| row.id == "row-r1"))
        .expect("source row");
    assert_eq!(
        row.properties.get(&relation.id).map(|property| &property.value),
        Some(&PropertyValue::Relation(vec![
            ion_of_notes::model::PageRef {
                id: "row-r2".to_string()
            }
        ]))
    );
    assert!(
        !workspace.set_relation_cell(
            "row-r1",
            &relation.id,
            &["row-r2".to_string(), "row-r3".to_string()]
        ),
        "single relations reject more than one target"
    );
    assert!(
        !workspace.set_relation_cell("row-r1", &relation.id, &["missing".to_string()]),
        "targets must exist in the related data source"
    );
    let targets = workspace
        .relation_targets("ds-p-tasks", &relation.id)
        .expect("relation targets");
    assert!(targets.rows.iter().any(|row| row.id == "row-r2"));
    let backlinks = workspace.relation_backlinks("row-r2");
    assert!(backlinks.contains(&("row-r1".to_string(), relation.id.clone())));
}

#[test]
fn v2_lists_databases_and_data_sources() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let response = server.handle(&v2_request(Method::Get, "/api/v2/databases", None));
    assert_eq!(response.status, 200);
    let databases: Vec<Database> = data(&response);
    assert!(databases.iter().any(|db| db.id == "db-p-tasks"));

    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/databases/db-p-tasks/data_sources",
        None,
    ));
    assert_eq!(response.status, 200);
    let sources: Vec<DataSource> = data(&response);
    assert!(sources.iter().any(|source| source.id == "ds-p-tasks"));
}

#[test]
fn v2_creates_database_and_data_source() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let database_input = DatabaseInput {
        title: "Projects".to_string(),
        parent_page_id: Some("p-home".to_string()),
        is_inline: true,
    };
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/databases",
        Some(serde_json::to_string(&database_input).unwrap()),
    ));
    assert_eq!(response.status, 201);
    let database: Database = data(&response);
    assert!(!database.id.is_empty());

    let source_input = DataSourceInput {
        title: "Tasks".to_string(),
        properties: BTreeMap::from([
            (
                "title".to_string(),
                Property::new("title", "Name", PropertyType::Title, PropertyConfig::None),
            ),
            ("status".to_string(), status_property()),
        ]),
    };
    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/databases/{}/data_sources", database.id),
        Some(serde_json::to_string(&source_input).unwrap()),
    ));
    assert_eq!(response.status, 201);
    let source: DataSource = data(&response);
    assert_eq!(source.properties.len(), 2);

    let response = server.handle(&v2_request(
        Method::Get,
        &format!("/api/v2/databases/{}", database.id),
        None,
    ));
    let refreshed: Database = data(&response);
    assert!(
        refreshed
            .data_sources
            .iter()
            .any(|ref_| ref_.id == source.id)
    );
}

#[test]
fn v2_data_source_query_paginates_rows() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/data_sources/ds-p-tasks/query?page_size=2",
        None,
    ));
    assert_eq!(response.status, 200);
    let first: ListResponse<Page> = list_data(&response);
    assert_eq!(first.results.len(), 2);
    assert!(first.has_more);

    let response = server.handle(&v2_request(
        Method::Post,
        &format!(
            "/api/v2/data_sources/ds-p-tasks/query?page_size=2&start_cursor={}",
            first.next_cursor.unwrap()
        ),
        None,
    ));
    let second: ListResponse<Page> = list_data(&response);
    assert!(second.results.len() <= 3);
}

#[test]
fn v2_page_property_items_and_write_clear() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));

    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/pages/row-r1/properties/status",
        None,
    ));
    assert_eq!(response.status, 200);
    let items: ListResponse<PageProperty> = list_data(&response);
    assert_eq!(items.results.len(), 1);
    assert_eq!(items.results[0].r#type, PropertyType::Status);

    let update = PagePropertiesInput {
        properties: BTreeMap::from([(
            "status".to_string(),
            PageProperty::new(
                "status",
                PropertyType::Status,
                PropertyValue::Status(Some(OptionRef {
                    id: "opt-done".to_string(),
                    name: "Done".to_string(),
                    color: "green".to_string(),
                })),
            ),
        )]),
    };
    let response = server.handle(&v2_request(
        Method::Patch,
        "/api/v2/pages/row-r1/properties",
        Some(serde_json::to_string(&update).unwrap()),
    ));
    assert_eq!(response.status, 200);

    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/pages/row-r1/properties/status",
        None,
    ));
    let items: ListResponse<PageProperty> = list_data(&response);
    match &items.results[0].value {
        PropertyValue::Status(Some(option)) => assert_eq!(option.name, "Done"),
        other => panic!("expected Done status, got {other:?}"),
    }

    let clear = PagePropertiesInput {
        properties: BTreeMap::from([(
            "status".to_string(),
            PageProperty::new(
                "status",
                PropertyType::Status,
                PropertyValue::clear(PropertyType::Status),
            ),
        )]),
    };
    let response = server.handle(&v2_request(
        Method::Patch,
        "/api/v2/pages/row-r1/properties",
        Some(serde_json::to_string(&clear).unwrap()),
    ));
    assert_eq!(response.status, 200);
    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/pages/row-r1/properties/status",
        None,
    ));
    let items: ListResponse<PageProperty> = list_data(&response);
    assert_eq!(items.results[0].value, PropertyValue::Status(None));

    // Omitted properties are preserved.
    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/pages/row-r1/properties/title",
        None,
    ));
    let items: ListResponse<PageProperty> = list_data(&response);
    assert_eq!(items.results.len(), 1);
}

#[test]
fn client_property_roundtrip() {
    let mut client = Client::with_token(WorkspaceServer::new(Workspace::seed("x")), "owner-token");
    let databases = client.list_databases_v2().unwrap();
    assert!(databases.iter().any(|db| db.id == "db-p-tasks"));

    let sources = client.list_data_sources_v2("db-p-tasks").unwrap();
    assert!(sources.iter().any(|source| source.id == "ds-p-tasks"));

    let rows = client.query_data_source_v2("ds-p-tasks").unwrap();
    assert_eq!(rows.len(), 5);

    let items = client.page_property_items_v2("row-r1", "title").unwrap();
    assert_eq!(items.len(), 1);
}
