//! Typed relation rollup tests (spec 583).

use ion_of_notes::model::{
    Decimal, PropertyType, PropertyValue, RollupResult, Workspace,
};

fn number(text: &str) -> Decimal {
    Decimal::parse(text).expect("decimal")
}

fn row_value(workspace: &Workspace, row_id: &str, property_id: &str) -> PropertyValue {
    workspace
        .data_source("ds-p-tasks")
        .and_then(|source| source.rows.iter().find(|row| row.id == row_id))
        .and_then(|row| row.properties.get(property_id))
        .map(|property| property.value.clone())
        .expect("property value")
}

#[test]
fn rollups_aggregate_related_rows_and_feed_formulas() {
    let mut workspace = Workspace::seed("rollups");
    workspace.ensure_data_sources();
    workspace.ensure_views();

    let points = workspace
        .add_data_source_property("ds-p-tasks", "Points", PropertyType::Number)
        .expect("points");
    let relation = workspace
        .add_relation_property("ds-p-tasks", "Links", "ds-p-tasks", false)
        .expect("relation");
    let rollup = workspace
        .add_rollup_property(
            "ds-p-tasks",
            "Linked points",
            &relation.id,
            &points.id,
            "sum",
        )
        .expect("rollup");
    workspace.set_relation_cell(
        "row-r1",
        &relation.id,
        &["row-r2".to_string(), "row-r3".to_string()],
    );
    workspace.set_database_cell(
        "row-r2",
        &points.id,
        PropertyValue::Number(Some(number("2.5"))),
    );
    workspace.set_database_cell(
        "row-r3",
        &points.id,
        PropertyValue::Number(Some(number("1.5"))),
    );
    assert_eq!(
        row_value(&workspace, "row-r1", &rollup.id),
        PropertyValue::Rollup(RollupResult::Number(Some(number("4"))))
    );

    for (function, expected) in [
        ("average", RollupResult::Number(Some(number("2")))),
        ("count", RollupResult::Number(Some(number("2")))),
        ("min", RollupResult::Number(Some(number("1.5")))),
        ("max", RollupResult::Number(Some(number("2.5")))),
    ] {
        assert!(workspace.set_rollup_config(
            "ds-p-tasks",
            &rollup.id,
            &relation.id,
            &points.id,
            function,
        ));
        assert_eq!(
            row_value(&workspace, "row-r1", &rollup.id),
            PropertyValue::Rollup(expected),
            "function {function}"
        );
    }

    assert!(workspace.set_rollup_config(
        "ds-p-tasks",
        &rollup.id,
        &relation.id,
        &points.id,
        "sum",
    ));
    let doubled = workspace
        .add_data_source_property("ds-p-tasks", "Double", PropertyType::Formula)
        .expect("formula");
    assert!(workspace.set_formula_expression(
        "ds-p-tasks",
        &doubled.id,
        "prop(\"Linked points\") * 2",
    ));
    assert_eq!(
        row_value(&workspace, "row-r1", &doubled.id),
        PropertyValue::Formula(ion_of_notes::model::FormulaResult::Number(Some(
            number("8")
        )))
    );

    assert!(workspace.set_rollup_config(
        "ds-p-tasks",
        &rollup.id,
        &relation.id,
        &points.id,
        "show_original",
    ));
    assert_eq!(
        row_value(&workspace, "row-r1", &rollup.id),
        PropertyValue::Rollup(RollupResult::Array(vec![
            PropertyValue::Number(Some(number("2.5"))),
            PropertyValue::Number(Some(number("1.5"))),
        ]))
    );

    assert!(workspace.set_rollup_config(
        "ds-p-tasks",
        &rollup.id,
        &relation.id,
        &points.id,
        "not_a_function",
    ));
    assert_eq!(
        row_value(&workspace, "row-r1", &rollup.id),
        PropertyValue::Rollup(RollupResult::Unsupported)
    );
}

#[test]
fn rollup_cycles_resolve_to_unsupported() {
    let mut workspace = Workspace::seed("rollup cycle");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    let relation = workspace
        .add_relation_property("ds-p-tasks", "Links", "ds-p-tasks", false)
        .expect("relation");
    let rollup = workspace
        .add_rollup_property("ds-p-tasks", "Cycle", &relation.id, "", "count")
        .expect("rollup");
    assert!(workspace.set_rollup_config(
        "ds-p-tasks",
        &rollup.id,
        &relation.id,
        &rollup.id,
        "show_original",
    ));
    workspace.set_relation_cell("row-r1", &relation.id, &["row-r2".to_string()]);
    workspace.set_relation_cell("row-r2", &relation.id, &["row-r2".to_string()]);
    assert_eq!(
        row_value(&workspace, "row-r1", &rollup.id),
        PropertyValue::Rollup(RollupResult::Unsupported)
    );
}
