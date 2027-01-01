//! Guard the architecture rules most likely to regress during local edits.

use std::path::Path;

fn check_sources(path: &Path, check: &impl Fn(&Path, &str)) {
    if path.is_dir() {
        for entry in path.read_dir().unwrap() {
            check_sources(&entry.unwrap().path(), check);
        }
    } else if path.extension().is_some_and(|extension| extension == "rs") {
        let source = std::fs::read_to_string(path).unwrap();
        check(path, &source);
    }
}

#[test]
fn domain_model_is_a_compiler_enforced_workspace_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("[workspace]"));
    assert!(manifest.contains("crates/ion-model"));
    assert!(manifest.contains("ion-model = { path = \"crates/ion-model\" }"));
    let model_manifest = std::fs::read_to_string(root.join("crates/ion-model/Cargo.toml")).unwrap();
    for forbidden in [
        "eframe", "egui", "axum", "tokio", "rusqlite", "postgres", "ureq", "tracing",
    ] {
        assert!(
            !model_manifest.contains(forbidden),
            "ion-model must stay free of infrastructure dependency {forbidden}"
        );
    }
    check_sources(&root.join("crates/ion-model/src"), &|path, source| {
        for forbidden in [
            "crate::ui",
            "crate::store",
            "crate::server",
            "crate::client",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} references forbidden layer {forbidden}",
                path.display()
            );
        }
    });
    let facade = std::fs::read_to_string(root.join("src/model.rs")).unwrap();
    assert!(facade.contains("pub use ion_model::*;"));
}

#[test]
fn shared_contract_is_a_separate_workspace_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("crates/ion-contract"));
    assert!(manifest.contains("ion-contract = { path = \"crates/ion-contract\" }"));
    let contract_manifest =
        std::fs::read_to_string(root.join("crates/ion-contract/Cargo.toml")).unwrap();
    for forbidden in [
        "eframe",
        "egui",
        "axum",
        "tokio",
        "rusqlite",
        "postgres",
        "openmls",
        "ion-model",
    ] {
        assert!(
            !contract_manifest.contains(forbidden),
            "ion-contract must stay independent of {forbidden}"
        );
    }
    let client = std::fs::read_to_string(root.join("src/client/mod.rs")).unwrap();
    assert!(client.contains("use ion_contract::{"));
    assert!(!client.contains("use crate::server::{\n    API_VERSION"));
    check_sources(&root.join("crates/ion-contract/src"), &|path, source| {
        for forbidden in [
            "crate::server",
            "crate::client",
            "crate::ui",
            "egui::",
            "axum::",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} references {forbidden}",
                path.display()
            );
        }
    });
}

#[test]
fn crypto_domain_is_compiler_enforced_ion_e2ee_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("crates/ion-e2ee"));
    assert!(manifest.contains("ion-e2ee = { path = \"crates/ion-e2ee\" }"));
    let e2ee_manifest = std::fs::read_to_string(root.join("crates/ion-e2ee/Cargo.toml")).unwrap();
    assert!(e2ee_manifest.contains("ion-model = { path = \"../ion-model\" }"));
    for forbidden in [
        "eframe",
        "egui",
        "axum",
        "tokio",
        "rusqlite",
        "postgres",
        "ureq",
        "tracing",
        "ion-contract",
    ] {
        assert!(
            !e2ee_manifest.contains(forbidden),
            "ion-e2ee must stay independent of {forbidden}"
        );
    }
    let model_manifest = std::fs::read_to_string(root.join("crates/ion-model/Cargo.toml")).unwrap();
    for forbidden in ["openmls", "hpke", "aes-gcm", "argon2"] {
        assert!(
            !model_manifest.contains(forbidden),
            "cryptographic dependency {forbidden} belongs in ion-e2ee"
        );
    }
    let facade = std::fs::read_to_string(root.join("src/model.rs")).unwrap();
    assert!(facade.contains("pub use ion_e2ee::*;"));
    check_sources(&root.join("crates/ion-e2ee/src"), &|path, source| {
        for forbidden in [
            "crate::ui",
            "crate::store",
            "crate::server",
            "crate::client",
            "egui::",
            "axum::",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} references forbidden layer {forbidden}",
                path.display()
            );
        }
    });
}

#[test]
fn typed_core_client_is_a_separate_ion_client_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("crates/ion-client"));
    assert!(manifest.contains("ion-client = { path = \"crates/ion-client\" }"));
    let client_manifest =
        std::fs::read_to_string(root.join("crates/ion-client/Cargo.toml")).unwrap();
    for required in ["ion-contract", "ion-model", "ion-e2ee"] {
        assert!(
            client_manifest.contains(required),
            "ion-client must depend on {required}"
        );
    }
    for forbidden in [
        "eframe",
        "egui",
        "axum",
        "tokio",
        "rusqlite",
        "postgres",
        "ureq",
        "tracing",
        "ion-of-notes",
    ] {
        assert!(
            !client_manifest.contains(forbidden),
            "ion-client must stay independent of {forbidden}"
        );
    }
    check_sources(&root.join("crates/ion-client/src"), &|path, source| {
        for forbidden in [
            "crate::server",
            "crate::client",
            "crate::ui",
            "crate::store",
            "crate::e2ee",
            "crate::model",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} references forbidden layer {forbidden}",
                path.display()
            );
        }
    });
    let facade = std::fs::read_to_string(root.join("src/client/mod.rs")).unwrap();
    assert!(facade.contains("ion_client::Client"));
}

#[test]
fn persistence_ports_are_consolidated_and_profile_free() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ports = std::fs::read_to_string(root.join("src/store/ports.rs")).unwrap();
    for required in [
        "pub trait WorkspaceStore",
        "pub trait CollabStore",
        "pub trait SnapshotStore",
        "pub trait ClusterDocumentStore",
        "pub trait RateLimitStore",
    ] {
        assert!(ports.contains(required), "ports.rs must declare {required}");
    }
    for forbidden in [
        "egui::",
        "eframe::",
        "crate::ui",
        "crate::server",
        "rusqlite",
        "postgres",
    ] {
        assert!(
            !ports.contains(forbidden),
            "ports.rs must stay adapter-free: {forbidden}"
        );
    }
    let store = std::fs::read_to_string(root.join("src/store.rs")).unwrap();
    assert!(store.contains("pub use ports::*;"));
    assert!(
        std::fs::read_to_string(root.join("docs/adr/adr-031-storage-ports-evaluation.md")).is_ok()
    );
}

#[test]
fn server_contracts_are_in_the_ion_server_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("crates/ion-server"));
    assert!(manifest.contains("ion-server = { path = \"crates/ion-server\" }"));
    let server_manifest =
        std::fs::read_to_string(root.join("crates/ion-server/Cargo.toml")).unwrap();
    assert!(server_manifest.contains("ion-contract"));
    for forbidden in [
        "eframe",
        "egui",
        "axum",
        "tokio",
        "rusqlite",
        "postgres",
        "ureq",
        "tracing",
        "ion-of-notes",
    ] {
        assert!(
            !server_manifest.contains(forbidden),
            "ion-server contracts must stay independent of {forbidden}"
        );
    }
    check_sources(&root.join("crates/ion-server/src"), &|path, source| {
        for forbidden in [
            "crate::server",
            "crate::ui",
            "crate::store",
            "crate::client",
            "egui::",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} references {forbidden}",
                path.display()
            );
        }
    });
    let policy = std::fs::read_to_string(root.join("src/server/routes/policy.rs")).unwrap();
    assert!(policy.contains("ion_server::policy"));
    let mutation = std::fs::read_to_string(root.join("crates/ion-server/src/mutation.rs")).unwrap();
    assert!(mutation.contains("pub struct ClusterMutationIdentity"));
    assert!(mutation.contains("pub struct ClusterMutationOutcome"));
    let facade = std::fs::read_to_string(root.join("src/cluster/mutations.rs")).unwrap();
    assert!(
        facade.contains("pub use ion_server::{ClusterMutationIdentity, ClusterMutationOutcome}")
    );
}

#[test]
fn operation_coordinators_stay_separated_from_presentation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in [
        "src/ui/account_operations.rs",
        "src/ui/workspace_operation.rs",
        "src/ui/transition/coordinator.rs",
    ] {
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(
            !source.contains("egui::") && !source.contains("eframe::"),
            "{path} must not depend on presentation crates"
        );
    }
    let editor = std::fs::read_to_string(root.join("src/ui/e2ee/editor.rs")).unwrap();
    assert!(
        !editor.contains("egui::Ui") && !editor.contains("render("),
        "E2EE operation coordinator must not own rendering"
    );
    let view = std::fs::read_to_string(root.join("src/ui/e2ee/editor/view.rs")).unwrap();
    assert!(view.contains("egui::Ui"), "E2EE rendering stays in view.rs");
}

#[test]
fn domain_and_store_keep_desktop_dependencies_out() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (layer, forbidden) in [
        (
            "model",
            &[
                "egui::",
                "eframe::",
                "crate::ui",
                "crate::store",
                "crate::server",
            ][..],
        ),
        ("store", &["egui::", "eframe::", "crate::ui"][..]),
    ] {
        for path in [format!("src/{layer}.rs"), format!("src/{layer}")] {
            check_sources(&root.join(path), &|path, source| {
                for line in source
                    .lines()
                    .filter(|line| !line.trim_start().starts_with("//"))
                {
                    for import in forbidden {
                        assert!(
                            !line.contains(import),
                            "{} refers to {import}",
                            path.display()
                        );
                    }
                }
            });
        }
    }
}

#[test]
fn cluster_event_coordination_has_explicit_owners() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let facade = std::fs::read_to_string(root.join("server.rs")).unwrap();
    for detail in [
        "fn cluster_pull_events(",
        "fn recover_cluster_reset(",
        "fn retry_pending_cluster_events(",
    ] {
        assert!(
            !facade.contains(detail),
            "cluster orchestration remains in the server facade: {detail}"
        );
    }
    for (path, responsibility) in [
        ("cluster/publication.rs", "struct PublicationQueue"),
        ("cluster/consumption.rs", "struct EventConsumer"),
        ("cluster/recovery.rs", "enum Recovery"),
        ("server/cluster.rs", "fn apply_cluster_event("),
    ] {
        let source = std::fs::read_to_string(root.join(path))
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        assert!(
            source.contains(responsibility),
            "{path} must own {responsibility}"
        );
    }
}

#[test]
fn shared_widgets_use_palette_and_spacing_tokens() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for source in ["src/ui/widgets.rs", "src/ui/widgets"] {
        check_sources(&root.join(source), &|path, source| {
            for line in source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
            {
                assert!(
                    !line.contains("Color32::from_rgb") && !line.contains("Color32::from_gray"),
                    "{} uses a literal color: {line}",
                    path.display()
                );
                if line.contains("spacing_mut().item_spacing")
                    && let Some((_, value)) = line.split_once('=')
                {
                    assert!(
                        value.contains("SPACE_") || value.contains("_GAP"),
                        "{} uses a spacing override without a token: {line}",
                        path.display()
                    );
                }
            }
        });
    }
}

#[test]
fn desktop_catalog_persistence_stays_in_the_session_layer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/ui"), &|path, source| {
        for name in ["save_catalog", "transition_local_workspace"] {
            assert!(
                !source
                    .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                    .any(|token| token == name),
                "{} bypasses the desktop catalog interface with {name}",
                path.display()
            );
        }
    });
}

#[test]
fn transition_rules_and_presentation_are_separated() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in [
        "src/ui/transition/state.rs",
        "src/ui/transition/coordinator.rs",
    ] {
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        for line in source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            assert!(
                !line.contains("egui") && !line.contains("IonOfNotesApp"),
                "{path} couples transition rules to the UI: {line}"
            );
        }
    }
    let presentation =
        std::fs::read_to_string(root.join("src/ui/transition/presentation.rs")).unwrap();
    assert!(!presentation.contains("IonOfNotesApp"));
    assert!(presentation.contains("action_button"));
    let recovery = std::fs::read_to_string(root.join("src/ui/transition/recovery.rs")).unwrap();
    assert!(!recovery.contains("CentralPanel"));
    assert!(recovery.contains("install_local_session"));
}

#[test]
fn browser_ui_stays_dom_based_and_server_web_is_desktop_free() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/server/web"), &|path, source| {
        for line in source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            for forbidden in ["egui::", "eframe::", "crate::ui"] {
                assert!(
                    !line.contains(forbidden),
                    "{} refers to {forbidden}",
                    path.display()
                );
            }
        }
    });
    for asset in ["portal.html", "portal.js", "portal.css"] {
        let source = std::fs::read_to_string(root.join("src/server/web/assets").join(asset))
            .unwrap()
            .replace("http://127.0.0.1:8787", "");
        assert!(
            !source.contains("https://"),
            "{asset} has an external origin"
        );
        assert!(
            !source.contains("http://"),
            "{asset} has an external origin"
        );
        assert!(!source.contains(".wasm"), "{asset} loads WASM");
        assert!(
            !source.contains("innerHTML"),
            "{asset} injects HTML strings"
        );
    }
    let html = std::fs::read_to_string(root.join("src/server/web/assets/portal.html")).unwrap();
    for line in html.lines().filter(|line| line.contains("<script")) {
        assert!(line.contains("src=\"/"), "inline script in portal: {line}");
    }
    let adr = std::fs::read_to_string(root.join("docs/adr/adr-020-web-ui-strategy.md")).unwrap();
    assert!(adr.contains("DOM-based client"));
    let index = std::fs::read_to_string(root.join("docs/index.md")).unwrap();
    let max_adr = std::fs::read_dir(root.join("docs/adr"))
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            name.strip_prefix("adr-")
                .and_then(|rest| rest.split('-').next())
                .and_then(|number| number.parse::<u32>().ok())
        })
        .max()
        .expect("at least one ADR");
    let expected_range = format!("docs/adr/adr-001..{max_adr:03}");
    assert!(
        index.contains(&expected_range),
        "docs/index.md must list all ADR files through {expected_range}"
    );
}

#[test]
fn transition_integration_consumes_departure_readiness() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/transition");
    let integration = std::fs::read_to_string(root.join("mod.rs")).unwrap();
    for detail in [
        "catalog_candidate",
        "has_pending_publication",
        "remote_commit_busy",
        "pending_crdt",
        "begin_persistence_barrier",
    ] {
        assert!(
            !integration.contains(detail),
            "transition depends on {detail}"
        );
    }
    assert!(integration.contains("departure_readiness"));
}

#[test]
fn server_does_not_silently_discard_direct_store_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/server"), &|path, source| {
        for line in source.lines().map(str::trim) {
            assert!(
                !(line.starts_with("let _ = ")
                    && line.contains("self.persistence.")
                    && line.contains("_store.")),
                "{} discards a store result: {line}",
                path.display()
            );
        }
    });
}

#[test]
fn no_placeholder_soon_entries_remain_in_menus_or_new_tab() {
    for source in [
        include_str!("../src/ui/dialogs/menus.rs"),
        include_str!("../src/ui/dialogs/search_window.rs"),
        include_str!("../src/ui/commands.rs"),
    ] {
        assert!(!source.contains("\"soon\""));
        assert!(!source.contains("New chat"));
    }
}

#[test]
fn android_spike_documents_toolchain_and_does_not_touch_default_build() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script =
        std::fs::read_to_string(root.join("scripts/powershell/android-spike.ps1")).unwrap();
    assert!(script.contains("ANDROID_NDK_HOME"));
    assert!(script.contains("aarch64-linux-android"));
    let adr =
        std::fs::read_to_string(root.join("docs/adr/adr-022-android-eframe-spike.md")).unwrap();
    assert!(adr.contains("spike") && adr.contains("NDK"));
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!cargo.contains("android-activity"));
}

#[test]
fn auth_and_webhook_services_own_their_runtime_state() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let persistence = std::fs::read_to_string(root.join("src/server/persistence/mod.rs")).unwrap();
    assert!(
        !persistence.contains("auth_store"),
        "Persistence must not own the auth store after spec-374"
    );
    let server = std::fs::read_to_string(root.join("src/server.rs")).unwrap();
    assert!(server.contains("auth: services::AuthService"));
    assert!(server.contains("webhooks: services::WebhookService"));
    assert!(!server.contains("struct WebhookRuntime"));
    let auth = std::fs::read_to_string(root.join("src/server/services/auth.rs")).unwrap();
    assert!(auth.contains("store: Box<dyn AuthStore>"));
    assert!(auth.contains("fn verify_login("));
    assert!(auth.contains("fn create_session("));
    assert!(auth.contains("fn resolve_session("));
    let webhooks = std::fs::read_to_string(root.join("src/server/services/webhooks.rs")).unwrap();
    assert!(webhooks.contains("struct WebhookService {"));
    assert!(webhooks.contains("fn prepare_jobs("));
    assert!(webhooks.contains("fn apply_delivery_results("));
}

#[test]
fn only_the_domain_event_boundary_calls_emit_webhook() {
    fn walk(path: &Path, events_file: &Path) {
        if path.is_dir() {
            for entry in path.read_dir().unwrap() {
                walk(&entry.unwrap().path(), events_file);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") && path != events_file {
            let source = std::fs::read_to_string(path).unwrap();
            assert!(
                !source.contains(".emit_webhook("),
                "{} bypasses DomainEvent/notify",
                path.display()
            );
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let server = root.join("src/server");
    walk(&server, &server.join("events.rs"));
}

#[test]
fn manual_http_parser_and_legacy_formatter_are_removed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let http = std::fs::read_to_string(root.join("src/server/http.rs")).unwrap();
    for forbidden in [
        "parse_http_request",
        "format_http_response",
        "serve_once",
        "MAX_HEAD_BYTES",
    ] {
        assert!(
            !http.contains(forbidden),
            "legacy parser helper {forbidden} remains"
        );
    }
    let server = std::fs::read_to_string(root.join("src/server.rs")).unwrap();
    assert!(!server.contains("parse_http_request"));
    assert!(!server.contains("format_http_response"));
    for path in ["tests/server.rs", "tests/contract.rs", "tests/limits.rs"] {
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(
            !source.contains("parse_http_request") && !source.contains("format_http_response"),
            "{path} still uses the removed HTTP parser helpers"
        );
    }
}

#[test]
fn renderers_accept_narrow_view_models() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (root_file, view_type) in [
        ("src/ui/render/sidebar.rs", "SidebarView"),
        ("src/ui/render/content.rs", "ContentView"),
    ] {
        let source = std::fs::read_to_string(root.join(root_file)).unwrap();
        assert!(source.contains(&format!("struct {view_type}")));
        assert!(
            source.contains("ViewState"),
            "the call-site conversion reads ViewState"
        );
    }
    for dir in ["src/ui/render/sidebar", "src/ui/render/content"] {
        check_sources(&root.join(dir), &|path, source| {
            assert!(
                !source.contains("ViewState"),
                "{} still depends on ViewState",
                path.display()
            );
        });
    }
    for path in ["src/ui/render/library.rs", "src/ui/render/database.rs"] {
        let source = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(!source.contains("ViewState"), "{path} still uses ViewState");
        assert!(
            source.contains("ContentView"),
            "{path} uses the content view"
        );
    }
}

#[test]
fn ui_stays_behind_the_typed_client_boundary() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/ui"), &|path, source| {
        for forbidden in [
            "RemoteRest",
            "RemoteApi",
            "RequestTransport",
            "CollabTransport",
            "MediaTransport",
            ".rest()",
            ".token()",
            "download_media_blob",
            "read_video_blob",
            "media_blob",
            "download_video_content",
            ".api_mut()",
            "crate::remote",
            "remote::",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} reaches through the typed client with {forbidden}",
                path.display()
            );
        }
    });
    for dir in ["src/ui/render/sidebar", "src/ui/render/content"] {
        check_sources(&root.join(dir), &|path, source| {
            for forbidden in ["IonOfNotesApp", "DesktopApi", "WorkspaceServer", "Client<"] {
                assert!(
                    !source.contains(forbidden),
                    "{} couples a renderer to {forbidden}",
                    path.display()
                );
            }
        });
    }
}

#[test]
fn account_mutations_run_on_background_jobs_without_blocking_passthroughs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = std::fs::read_to_string(root.join("src/app.rs")).unwrap();
    for passthrough in [
        "pub fn change_remote_password",
        "pub fn reset_remote_password",
        "pub fn register_server_account",
    ] {
        assert!(
            !app.contains(passthrough),
            "composition root exposes blocking account passthrough {passthrough}"
        );
    }
    for background in [
        "spawn_remote_account_job",
        "spawn_remote_registration",
        "desktop-account-job",
        "desktop-registration",
    ] {
        assert!(
            app.contains(background),
            "composition root lost background account job {background}"
        );
    }
    check_sources(&root.join("src/ui/apply"), &|path, source| {
        for blocking in [
            "ureq",
            "std::net",
            ".handle(&",
            "crate::remote",
            "remote::",
            "change_remote_password",
            "reset_remote_password",
            "register_server_account",
        ] {
            assert!(
                !source.contains(blocking),
                "{} performs or calls blocking I/O ({blocking}) in a UI handler",
                path.display()
            );
        }
    });
    let server_handlers = std::fs::read_to_string(root.join("src/ui/apply/server.rs")).unwrap();
    assert!(server_handlers.contains("spawn_remote_account_job"));
    assert!(server_handlers.contains("spawn_remote_registration"));
    let media = std::fs::read_to_string(root.join("src/ui/media_operation.rs")).unwrap();
    assert!(!media.contains("RequestTransport"));
    assert!(!media.contains("MediaTransport"));
    assert!(media.contains("Client<DesktopApi>"));
}

#[test]
fn account_operation_lifecycle_is_owned_by_one_controller() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let controller_path = root.join("src/ui/account_operations.rs");
    let controller = std::fs::read_to_string(&controller_path)
        .expect("account operation controller module must exist");
    for expected in [
        "struct AccountOperations",
        "struct AccountOperationView",
        "enum AccountOperationAction",
        "fn submit(",
        "fn poll(",
        "fn discard(",
        "fn view(",
    ] {
        assert!(
            controller.contains(expected),
            "account operation controller is missing {expected}"
        );
    }
    let facade = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
    assert!(facade.contains("mod account_operations;"));
    assert!(!facade.contains("mod account_job;"));
    assert!(
        !root.join("src/ui/account_job.rs").exists(),
        "old split account_job module must be replaced by the controller"
    );
    let app = std::fs::read_to_string(root.join("src/ui/app.rs")).unwrap();
    assert!(app.contains("account_operations: super::account_operations::AccountOperations"));
    assert!(!app.contains("account_job"));
    let server = std::fs::read_to_string(root.join("src/ui/apply/server.rs")).unwrap();
    assert!(server.contains("account_operations"));
    assert!(!server.contains("self.server.account_job"));
    let view = std::fs::read_to_string(root.join("src/ui/view.rs")).unwrap();
    assert!(view.contains("account_operation: super::account_operations::AccountOperationView"));
    let transition = std::fs::read_to_string(root.join("src/ui/transition/readiness.rs")).unwrap();
    assert!(transition.contains("account_operations.is_pending()"));
}

#[test]
fn device_protocol_has_dedicated_adapters() {
    let shared = include_str!("../src/server/handlers/shared.rs");
    assert!(!shared.contains("DeviceVerificationCreateInput"));
    assert!(!shared.contains("DeviceEnrollmentInput"));
    assert!(!include_str!("../src/e2ee.rs").contains("pub fn start_device_verification"));
}

#[test]
fn desktop_comment_flows_use_composite_submissions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/ui"), &|path, source| {
        for forbidden in ["upload_comment_attachment(", "create_comment_v2("] {
            assert!(
                !source.contains(forbidden),
                "{} must use CommentSubmission instead of {forbidden}",
                path.display()
            );
        }
    });
}

#[test]
fn persistence_module_splits_admission_worker_recovery() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/server/persistence");
    let module = std::fs::read_to_string(root.join("mod.rs")).unwrap();
    for child in ["admission", "worker", "recovery"] {
        assert!(
            module.contains(&format!("mod {child};")),
            "missing {child} module"
        );
        let source = std::fs::read_to_string(root.join(format!("{child}.rs"))).unwrap();
        assert!(
            !source.trim().is_empty(),
            "{child}.rs must own its responsibility"
        );
    }
    let admission = std::fs::read_to_string(root.join("admission.rs")).unwrap();
    let worker = std::fs::read_to_string(root.join("worker.rs")).unwrap();
    let recovery = std::fs::read_to_string(root.join("recovery.rs")).unwrap();
    assert!(admission.contains("fn ensure_persistence_write_admitted"));
    assert!(worker.contains("fn enable_async_persistence"));
    assert!(recovery.contains("fn recover_failed_async_mutation"));
}
