//! SDK, integration and n8n example drift checks (spec 589).

use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[test]
fn typescript_and_python_sdks_match_the_v2_contract() {
    let typescript = read("sdk/typescript/ion-of-notes.mjs");
    let package = read("sdk/typescript/package.json");
    assert!(package.contains("\"name\": \"@ion-of-notes/sdk\""));
    assert!(package.contains("\"type\": \"module\""));
    for marker in [
        "Ion-Of-Notes-Version",
        "Bearer ",
        "listPages",
        "getPage",
        "createPage",
        "updatePage",
        "queryView",
        "listDatabases",
        "createDatabase",
        "createToken",
        "deleteToken",
        "/api/v2/openapi.json",
    ] {
        assert!(
            typescript.contains(marker),
            "TypeScript SDK missing {marker}"
        );
    }

    let python = read("sdk/python/ion_of_notes.py");
    assert!(python.contains("class Client"));
    for marker in [
        "Ion-Of-Notes-Version",
        "Bearer ",
        "list_pages",
        "get_page",
        "create_page",
        "update_page",
        "query_view",
        "list_databases",
        "create_database",
        "create_token",
        "delete_token",
        "/api/v2/openapi.json",
    ] {
        assert!(python.contains(marker), "Python SDK missing {marker}");
    }
    assert!(python.contains("urllib.request"));
    assert!(
        !python.contains("requests."),
        "SDK must not require third-party packages"
    );
}

#[test]
fn n8n_example_is_valid_json_and_uses_scoped_bearer_auth() {
    let workflow: Value = serde_json::from_str(&read("sdk/n8n/ion-of-notes-pages.workflow.json"))
        .expect("workflow JSON");
    let nodes = workflow["nodes"].as_array().expect("nodes");
    assert!(nodes.iter().any(|node| {
        node["parameters"]["url"].as_str().is_some_and(|url| {
            url.contains("/api/v2/pages") || url.contains("{{$credentials.url}}")
        })
    }));
    let readme = read("sdk/n8n/README.md");
    for marker in [
        "Ion-Of-Notes-Version",
        "content:read",
        "ion_tok_",
        "Import from File",
        "ion-of-notes-pages.workflow.json",
    ] {
        assert!(readme.contains(marker), "n8n guide missing {marker}");
    }
}

#[test]
fn sdk_readme_links_the_openapi_contract_and_auth_header() {
    let readme = read("sdk/README.md");
    for marker in [
        "../docs/api-contract.md",
        "/api/v2/openapi.json",
        "Ion-Of-Notes-Version",
        "Bearer",
        "ion_tok_",
        "sdk/typescript",
        "sdk/python",
        "sdk/n8n",
    ] {
        assert!(readme.contains(marker), "SDK overview missing {marker}");
    }
}
