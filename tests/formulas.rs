//! Typed database formula evaluation tests (spec 582).

mod common;

use common::{data, v2_request};
use ion_of_notes::model::{
    Decimal, FormulaResult, PropertyType, PropertyValue, ViewQueryResult, Workspace,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

fn formula_value(workspace: &Workspace, row_id: &str, property_id: &str) -> PropertyValue {
    workspace
        .data_source("ds-p-tasks")
        .and_then(|source| source.rows.iter().find(|row| row.id == row_id))
        .and_then(|row| row.properties.get(property_id))
        .map(|property| property.value.clone())
        .expect("formula property value")
}

fn number(text: &str) -> Decimal {
    Decimal::parse(text).expect("decimal")
}

#[test]
fn formula_properties_evaluate_arithmetic_properties_and_functions() {
    let mut workspace = Workspace::seed("formulas");
    workspace.ensure_data_sources();
    workspace.ensure_views();

    let price = workspace
        .add_data_source_property("ds-p-tasks", "Price", PropertyType::Number)
        .expect("price property");
    let quantity = workspace
        .add_data_source_property("ds-p-tasks", "Quantity", PropertyType::Number)
        .expect("quantity property");
    let total = workspace
        .add_data_source_property("ds-p-tasks", "Total", PropertyType::Formula)
        .expect("total formula");
    assert!(workspace.set_formula_expression(
        "ds-p-tasks",
        &total.id,
        "if(Quantity > 1, Price * Quantity * 1.1, Price + 0.25)",
    ));
    assert!(workspace.set_database_cell(
        "row-r1",
        &price.id,
        PropertyValue::Number(Some(number("10.5"))),
    ));
    assert!(workspace.set_database_cell(
        "row-r1",
        &quantity.id,
        PropertyValue::Number(Some(number("2"))),
    ));
    assert_eq!(
        formula_value(&workspace, "row-r1", &total.id),
        PropertyValue::Formula(FormulaResult::Number(Some(number("23.1"))))
    );

    assert!(workspace.set_database_cell(
        "row-r2",
        &price.id,
        PropertyValue::Number(Some(number("4"))),
    ));
    assert!(workspace.set_database_cell(
        "row-r2",
        &quantity.id,
        PropertyValue::Number(Some(number("1"))),
    ));
    assert_eq!(
        formula_value(&workspace, "row-r2", &total.id),
        PropertyValue::Formula(FormulaResult::Number(Some(number("4.25"))))
    );
}

#[test]
fn server_view_queries_return_recomputed_formula_values() {
    let mut workspace = Workspace::seed("server formulas");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    let price = workspace
        .add_data_source_property("ds-p-tasks", "Price", PropertyType::Number)
        .expect("price");
    let total = workspace
        .add_data_source_property("ds-p-tasks", "Total", PropertyType::Formula)
        .expect("formula");
    workspace.set_formula_expression("ds-p-tasks", &total.id, "Price * 2");
    let mut server = WorkspaceServer::new(workspace);
    // Update through the public page-properties route, as an API client would.
    let patch = format!(
        r#"{{"properties":{{"{}":{{"id":"{}","type":"number","value":{{"Number":7.5}}}}}}}}"#,
        price.id, price.id
    );
    let response = server.handle(&v2_request(
        Method::Patch,
        "/api/v2/pages/row-r1/properties",
        Some(patch),
    ));
    assert_eq!(response.status, 200);
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/views/view-ds-p-tasks/query",
        None,
    ));
    assert_eq!(response.status, 200);
    let result: ViewQueryResult = data(&response);
    let row = result
        .pages
        .iter()
        .find(|row| row.id == "row-r1")
        .expect("row");
    assert_eq!(
        row.properties
            .get(&total.id)
            .map(|property| property.value.clone()),
        Some(PropertyValue::Formula(FormulaResult::Number(Some(
            Decimal::parse("15").unwrap()
        ))))
    );
}

#[test]
fn formulas_resolve_properties_by_name_and_id_and_detect_cycles() {
    let mut workspace = Workspace::seed("formula refs");
    workspace.ensure_data_sources();
    workspace.ensure_views();

    let flag = workspace
        .add_data_source_property("ds-p-tasks", "Flag", PropertyType::Checkbox)
        .expect("checkbox");
    let label = workspace
        .add_data_source_property("ds-p-tasks", "Label", PropertyType::Formula)
        .expect("label formula");
    assert!(workspace.set_formula_expression(
        "ds-p-tasks",
        &label.id,
        "if(Flag, concat(prop(\"Name\"), \"!\"), \"off\")",
    ));
    assert!(workspace.set_database_cell("row-r1", &flag.id, PropertyValue::Checkbox(true)));
    assert_eq!(
        formula_value(&workspace, "row-r1", &label.id),
        PropertyValue::Formula(FormulaResult::String(Some(
            "Draft the project brief!".to_string()
        )))
    );

    let first = workspace
        .add_data_source_property("ds-p-tasks", "Cycle A", PropertyType::Formula)
        .expect("first formula");
    let second = workspace
        .add_data_source_property("ds-p-tasks", "Cycle B", PropertyType::Formula)
        .expect("second formula");
    assert!(workspace.set_formula_expression("ds-p-tasks", &first.id, "prop(\"Cycle B\") + 1"));
    assert!(workspace.set_formula_expression("ds-p-tasks", &second.id, "prop(\"Cycle A\") + 1"));
    assert_eq!(
        formula_value(&workspace, "row-r1", &first.id),
        PropertyValue::Formula(FormulaResult::Unsupported)
    );
    assert_eq!(
        formula_value(&workspace, "row-r1", &second.id),
        PropertyValue::Formula(FormulaResult::Unsupported)
    );

    assert!(workspace.set_formula_expression("ds-p-tasks", &label.id, "unknown function(1)"));
    assert_eq!(
        formula_value(&workspace, "row-r1", &label.id),
        PropertyValue::Formula(FormulaResult::Unsupported)
    );
}
