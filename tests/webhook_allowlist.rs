use ion_of_notes::webhooks::{host_matches_allowlist, is_allowed_url};

#[test]
fn webhook_egress_allowlist_matches_exact_wildcards_and_empty_default() {
    assert!(host_matches_allowlist("hooks.example.com", ""));
    assert!(host_matches_allowlist(
        "hooks.example.com",
        "hooks.example.com"
    ));
    assert!(host_matches_allowlist("hooks.example.com", "*.example.com"));
    assert!(host_matches_allowlist("example.com", "*.example.com"));
    assert!(!host_matches_allowlist(
        "evil.test",
        "hooks.example.com, *.example.com"
    ));
    assert!(host_matches_allowlist("anything.test", "*"));
    assert!(is_allowed_url("https://hooks.example.com/hook", false));
    assert!(!is_allowed_url("http://hooks.example.com/hook", false));
    assert!(!is_allowed_url("https://127.0.0.1/hook", false));
    assert!(is_allowed_url("http://127.0.0.1:9999/hook", true));
}
