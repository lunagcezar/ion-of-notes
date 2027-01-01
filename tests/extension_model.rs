//! Extension boundary decision checks (spec 592).

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn extension_decision_keeps_webhooks_tokens_and_sdks_as_the_stable_boundary() {
    let adr = std::fs::read_to_string(root().join("docs/adr/adr-027-extension-model.md"))
        .expect("extension ADR");
    for marker in [
        "API",
        "WebSocket",
        "scoped integration tokens",
        "webhooks",
        "OpenAPI",
        "TypeScript/Python",
        "plugin runtime",
        "not",
        "dogfooding",
        "capability-scoped",
        "compatibility",
    ] {
        assert!(
            adr.to_lowercase().contains(&marker.to_lowercase()),
            "extension ADR is missing {marker}"
        );
    }
    let index = std::fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(index.contains("adr-027-extension-model.md"));
    assert!(index.contains("docs/adr/adr-001..033"));
    assert!(index.contains("adr-029-e2ee-protocol.md"));
}
