mod common;

use ion_of_notes::model::{Page, Workspace};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

#[test]
fn custom_templates_create_search_apply_independently_and_delete() {
    let mut server = WorkspaceServer::new(Workspace::seed("templates"));
    let create = |server: &mut WorkspaceServer, name: &str, page_id: &str| {
        server.handle(&common::v2_request(
            Method::Post,
            "/api/v2/templates",
            Some(
                serde_json::json!({
                    "name": name,
                    "description": "Reusable layout",
                    "page_id": page_id,
                })
                .to_string(),
            ),
        ))
    };
    let response = create(&mut server, "Launch plan", "p-start");
    assert_eq!(response.status, 201, "{}", response.body);
    let template: serde_json::Value = common::data(&response);
    let template_id = template["id"].as_str().expect("template id").to_string();
    let original = server.workspace.page("p-start").unwrap().clone();

    let second = create(&mut server, "Second template", "p-home");
    assert_eq!(second.status, 201);
    let invalid = create(&mut server, "  ", "p-start");
    assert_eq!(invalid.status, 400, "{}", invalid.body);
    let missing = create(&mut server, "Missing", "nope");
    assert_eq!(missing.status, 404, "{}", missing.body);

    let list = server.handle(&common::v2_request(Method::Get, "/api/v2/templates", None));
    assert_eq!(list.status, 200);
    let listed: Vec<serde_json::Value> = common::data(&list);
    assert_eq!(listed.len(), 2);

    let filtered = server.handle(&common::v2_request(
        Method::Get,
        "/api/v2/templates?q=launch",
        None,
    ));
    let filtered: Vec<serde_json::Value> = common::data(&filtered);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["name"], "Launch plan");

    let applied = server.handle(&common::v2_request(
        Method::Post,
        &format!("/api/v2/templates/{template_id}/apply"),
        None,
    ));
    assert_eq!(applied.status, 201, "{}", applied.body);
    let page: Page = common::data(&applied);
    assert_ne!(page.id, "p-start");
    assert_ne!(page.id, original.id);
    assert_eq!(page.title, original.title);
    assert_ne!(
        page.blocks[0].id, original.blocks[0].id,
        "template blocks get fresh ids"
    );
    assert!(
        server
            .workspace
            .pages
            .iter()
            .filter(|candidate| candidate.blocks.iter().any(|b| b.id == page.blocks[0].id))
            .count()
            == 1
    );

    let again = server.handle(&common::v2_request(
        Method::Post,
        &format!("/api/v2/templates/{template_id}/apply"),
        None,
    ));
    let again: Page = common::data(&again);
    assert_ne!(again.id, page.id);
    assert_ne!(again.blocks[0].id, page.blocks[0].id);

    assert_eq!(
        server
            .handle(&common::v2_request(
                Method::Post,
                &format!("/api/v2/templates/{template_id}/apply"),
                None
            ))
            .status,
        201
    );
    let delete = server.handle(&common::v2_request(
        Method::Delete,
        &format!("/api/v2/templates/{template_id}"),
        None,
    ));
    assert_eq!(delete.status, 200, "{}", delete.body);
    let gone = server.handle(&common::v2_request(
        Method::Post,
        &format!("/api/v2/templates/{template_id}/apply"),
        None,
    ));
    assert_eq!(gone.status, 404, "{}", gone.body);
    assert!(
        server.workspace.page("p-start").is_some(),
        "applying or deleting a template never mutates the source page"
    );

    let json = serde_json::to_string(&server.workspace).unwrap();
    let restored: Workspace = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.settings.custom_templates.len(), 1);
}
