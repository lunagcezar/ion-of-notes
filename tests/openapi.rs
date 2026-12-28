//! OpenAPI 3.1 contract tests (spec 587).

mod common;

use common::{data, v2_request};
use ion_of_notes::model::Workspace;
use ion_of_notes::server::{
    Method, RequestTransport, WorkspaceServer, openapi_document, route_policies,
};
use serde_json::Value;

#[test]
fn openapi_document_version_and_every_route_policy_are_published() {
    let mut server = WorkspaceServer::new(Workspace::seed("openapi"));
    let response = server.handle(&v2_request(Method::Get, "/api/v2/openapi.json", None));
    assert_eq!(response.status, 200, "{}", response.body);
    let document: Value = data(&response);
    assert_eq!(document["openapi"], "3.1.0");
    assert_eq!(document["info"]["title"], "ion-of-notes API");
    assert!(document["components"]["securitySchemes"]["bearerAuth"].is_object());
    assert_eq!(
        document["paths"]["/api/v2/openapi.json"]["get"]["operationId"],
        "getOpenApi"
    );

    let exported = openapi_document();
    assert_eq!(exported, document);
    let paths = exported["paths"].as_object().expect("paths");
    for policy in route_policies() {
        let path = policy.openapi_path();
        assert!(
            paths.contains_key(&path),
            "policy path {path} is missing from OpenAPI"
        );
        for method in policy.methods {
            let method = method.as_str().to_ascii_lowercase();
            assert!(
                paths[&path].get(&method).is_some(),
                "{method} {path} is missing from OpenAPI"
            );
        }
    }
    assert!(route_policies().iter().any(|policy| {
        policy.path == "/api/v2/openapi.json" && policy.methods.contains(&Method::Get)
    }));
}

#[test]
fn openapi_schema_covers_typed_database_and_browser_contract_extensions() {
    let document = openapi_document();
    let schemas = document["components"]["schemas"]
        .as_object()
        .expect("schemas");
    for required in [
        "ApiError",
        "ListResponse",
        "Page",
        "Block",
        "Database",
        "DataSource",
        "Property",
        "View",
    ] {
        assert!(schemas.contains_key(required), "missing schema {required}");
    }
    assert_eq!(
        document["components"]["securitySchemes"]["bearerAuth"]["scheme"],
        "bearer"
    );
    assert!(
        document["info"]["description"]
            .as_str()
            .is_some_and(|text| text.contains("Ion-Of-Notes-Version"))
    );
    assert!(document["paths"]["/api/v2/realtime/ticket"]["post"].is_object());
}
