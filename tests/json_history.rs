mod common;

use ion_of_notes::collab::{CollabState, PageVersion};
use ion_of_notes::model::Workspace;
use ion_of_notes::store::{load_collab, save_collab};
use std::sync::Arc;

fn base_versions() -> (CollabState, PageVersion, PageVersion) {
    let workspace = Workspace::seed("history");
    let home = workspace.page("p-home").unwrap().clone();
    let start = workspace.page("p-start").unwrap().clone();
    let mut state = CollabState::new();
    state.record_version(&home, "owner");
    state.record_version(&start, "owner");
    let home_v1 = state
        .versions
        .iter()
        .find(|v| v.page_id == "p-home")
        .cloned()
        .unwrap();
    let start_v1 = state
        .versions
        .iter()
        .find(|v| v.page_id == "p-start")
        .cloned()
        .unwrap();
    (state, home_v1, start_v1)
}

fn next_revision(base: &PageVersion, version: u64, title: &str) -> PageVersion {
    PageVersion {
        version,
        page_id: base.page_id.clone(),
        title: title.to_string(),
        actor: "owner".into(),
        updated_at: "2026-12-19T00:00:00Z".into(),
        snapshot: Arc::clone(&base.snapshot),
    }
}

#[test]
fn json_history_is_incremental_migrates_legacy_and_reports_corruption() {
    let path = common::temp_path("incremental-json", "json");
    let dir = path.with_extension("history");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&path);

    // Legacy file with inline versions migrates without losing data.
    let (legacy, _home_v1, start_v1) = base_versions();
    std::fs::write(&path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();
    let loaded = load_collab(&path).unwrap();
    assert_eq!(loaded.versions, legacy.versions);

    let mut state = loaded;
    let home_v2 = next_revision(&start_v1, 2, "Home revision 2");
    let mut home_v2 = home_v2;
    home_v2.page_id = "p-home".into();
    state.versions.push(home_v2);
    save_collab(&path, &state).unwrap();
    assert_eq!(load_collab(&path).unwrap(), state);

    // Metadata stores no embedded history versions; revision files are separate.
    let metadata: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(metadata["versions"], serde_json::json!([]));
    assert!(dir.join("index.json").exists());
    let files_before: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter(|name| name != "index.json")
        .collect();
    assert_eq!(files_before.len(), 3);

    // Adding one revision creates exactly one new file and leaves old files.
    let old_file = files_before
        .iter()
        .find(|name| name.to_string_lossy().ends_with("-1.json"))
        .unwrap()
        .clone();
    let old_bytes = std::fs::read(dir.join(&old_file)).unwrap();
    let start_v2 = next_revision(&start_v1, 2, "Getting Started revision 2");
    state.versions.push(start_v2);
    save_collab(&path, &state).unwrap();
    let files_after: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter(|name| name != "index.json")
        .collect();
    assert_eq!(files_after.len(), 4);
    assert_eq!(std::fs::read(dir.join(&old_file)).unwrap(), old_bytes);

    // Pruning removes the corresponding file.
    let pruned = state
        .versions
        .iter()
        .find(|revision| revision.page_id == "p-home" && revision.version == 1)
        .unwrap()
        .clone();
    let pruned_name = format!("{}-1.json", ion_of_notes::auth::hash_token(&pruned.page_id));
    state
        .versions
        .retain(|revision| !(revision.page_id == "p-home" && revision.version == 1));
    save_collab(&path, &state).unwrap();
    assert!(!dir.join(&pruned_name).exists());
    assert_eq!(load_collab(&path).unwrap(), state);

    // Corrupt revision file is explicit and preserved.
    let corrupt = dir.join(&pruned_name.replace("-1.json", "-2.json"));
    let target = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|entry| entry.file_name().is_some_and(|name| name != "index.json"))
        .unwrap();
    std::fs::write(&target, "not json").unwrap();
    let error = load_collab(&path).expect_err("corruption must be reported");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "not json");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&path);
    let _ = corrupt;
}
