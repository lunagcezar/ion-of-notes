//! Tests for JSON persistence (public API only).

mod common;

use common::{remove, temp_path};
use ion_of_notes::model::{Workspace, WorkspaceCatalog};
use ion_of_notes::store;

#[test]
fn platform_profile_directories() {
    let expected = std::env::var_os("ION_TEST_EXPECTED_DATA");
    if let Some(expected) = expected {
        assert_eq!(store::data_directory(), std::path::PathBuf::from(expected));
        assert_eq!(
            store::config_directory(),
            std::path::PathBuf::from(std::env::var_os("ION_TEST_EXPECTED_CONFIG").unwrap())
        );
        return;
    }

    let root = common::temp_dir("platform-profile-paths");
    let run = |data: &str, config: &str, override_root: Option<&str>, xdg: Option<&str>| {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "platform_profile_directories"])
            .env_remove("ION_OF_NOTES_DATA_DIR")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env("HOME", &root)
            .env("USERPROFILE", &root)
            .env("LOCALAPPDATA", root.join("Local"))
            .env("APPDATA", root.join("Roaming"))
            .env(
                "ION_TEST_EXPECTED_DATA",
                root.join(data).join("ion-of-notes"),
            )
            .env(
                "ION_TEST_EXPECTED_CONFIG",
                root.join(config).join("ion-of-notes"),
            );
        if let Some(path) = override_root {
            child.env("ION_OF_NOTES_DATA_DIR", root.join(path));
        }
        if let Some(path) = xdg {
            child
                .env("XDG_DATA_HOME", path)
                .env("XDG_CONFIG_HOME", path);
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    };

    run("override", "override", Some("override"), None);
    #[cfg(windows)]
    run("Local", "Roaming", None, None);
    #[cfg(target_os = "linux")]
    {
        run(".local/share", ".config", None, Some("relative"));
        let xdg = root.join("xdg");
        run("xdg", "xdg", None, xdg.to_str());
        let legacy = root.join("ion-of-notes");
        std::fs::create_dir(&legacy).unwrap();
        store::save(&legacy.join("workspace.json"), &Workspace::seed("legacy")).unwrap();
        run("", ".config", None, None);
        std::fs::create_dir_all(root.join(".local/share/ion-of-notes")).unwrap();
        run(".local/share", ".config", None, None);
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn upload_directory_validation_creates_and_rejects_non_directories() {
    let root = common::temp_dir("upload-directory-validation");
    let uploads = root.join("ion-of-notes").join("uploads");
    ion_of_notes::store::validate_upload_directory(&uploads).expect("create writable uploads");
    assert!(uploads.is_dir());
    assert_eq!(
        ion_of_notes::store::uploads_dir().file_name().unwrap(),
        "uploads"
    );
    let blocked = root.join("blocked");
    std::fs::write(&blocked, b"file").unwrap();
    assert_eq!(
        ion_of_notes::store::validate_upload_directory(&blocked)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_catalog_roundtrip_keeps_the_active_workspace() {
    let workspace_path = temp_path("catalog-workspace", "json");
    let catalog_path = temp_path("catalog", "json");
    let mut first = Workspace::seed("First");
    first.settings.id = "first".to_string();
    let mut second = Workspace::seed("Second");
    second.settings.id = "second".to_string();
    let mut catalog = WorkspaceCatalog::new(first);
    catalog.add(second);
    store::save_catalog(&catalog_path, &catalog).unwrap();
    let loaded = store::load_catalog_or_seed(&catalog_path, &workspace_path).unwrap();
    assert_eq!(loaded.summaries().len(), 2);
    assert_eq!(loaded.active_id, "second");
    remove(&catalog_path);
    remove(&workspace_path);
}

#[test]
fn save_and_load_roundtrip() {
    let path = temp_path("roundtrip", "json");
    let ws = Workspace::seed("disk");
    store::save(&path, &ws).unwrap();
    let loaded = store::load(&path).unwrap();
    assert_eq!(ws, loaded);
    remove(&path);
}

#[test]
fn save_is_atomic_and_leaves_no_temporary_file() {
    let path = temp_path("atomic", "json");
    remove(&path);
    let ws = Workspace::seed("atomic");
    store::save(&path, &ws).unwrap();
    assert_eq!(store::load(&path).unwrap(), ws);
    let temporary = path.with_extension("tmp");
    assert!(!temporary.exists(), "temporary save file must be removed");
    remove(&path);
}

#[test]
fn load_or_seed_creates_file() {
    let path = temp_path("seed", "json");
    remove(&path);
    let ws = store::load_or_seed(&path).unwrap();
    assert!(path.exists());
    assert!(!ws.pages.is_empty());
    remove(&path);
}

#[test]
fn corrupt_file_is_preserved_and_loading_fails() {
    let path = temp_path("corrupt", "json");
    std::fs::write(&path, "not json at all").unwrap();
    let error = store::load_or_seed(&path).expect_err("corrupt data must not be replaced");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "not json at all",
        "the original file is the recovery evidence"
    );
    remove(&path);
}
