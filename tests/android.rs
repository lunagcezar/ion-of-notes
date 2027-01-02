//! Android target, platform boundary and tablet verification tests.

mod common;

use ion_of_notes::app::platform::{
    InputProfile, LifecycleAction, LifecycleEvent, MIN_TOUCH_TARGET, Platform, lifecycle_action,
    prepare_data_directory, profile_paths,
};

#[test]
fn android_smoke_script_requires_emulator_and_captures_evidence() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script =
        std::fs::read_to_string(root.join("scripts/powershell/smoke-android.ps1")).unwrap();
    for required in [
        "Android SDK not found",
        "No Android system image is installed",
        "emulator.exe",
        "wait-for-device",
        "sys.boot_completed",
        "adb",
        "am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity",
        "pidof com.ionofnotes.app",
        "screencap",
        "logcat",
        "summary.json",
        "emu kill",
    ] {
        assert!(
            script.contains(required),
            "smoke-android.ps1 is missing {required}"
        );
    }
    let manifest = std::fs::read_to_string(root.join("android/AndroidManifest.xml")).unwrap();
    assert!(manifest.contains("package=\"com.ionofnotes.app\""));
    assert!(manifest.contains("com.ionofnotes.app.IonActivity"));
    assert!(manifest.contains("android:hasCode=\"true\""));
    assert!(manifest.contains("sensorLandscape"));
    let docs = std::fs::read_to_string(root.join("docs/operations/android-build.md")).unwrap();
    assert!(docs.contains("scripts/powershell/smoke-android.ps1"));
    assert!(
        docs.contains("Runtime verified") || docs.contains("runtime verification remains pending")
    );
}

#[test]
fn android_physical_smoke_scripts_and_evidence_contract_are_documented() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (path, required) in [
        (
            "scripts/bash/smoke-android-physical.sh",
            vec![
                "devices -l",
                "KEYCODE_WAKEUP",
                "dismiss-keyguard",
                "am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity",
                "pidof com.ionofnotes.app",
                "exec-out",
                "screencap",
                "summary.json",
                "first-frame.png",
            ],
        ),
        (
            "scripts/powershell/smoke-android-physical.ps1",
            vec![
                "devices -l",
                "KEYCODE_WAKEUP",
                "dismiss-keyguard",
                "am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity",
                "pidof com.ionofnotes.app",
                "screencap",
                "summary.json",
                "first-frame.png",
            ],
        ),
    ] {
        let script = std::fs::read_to_string(root.join(path)).unwrap();
        for needle in required {
            assert!(script.contains(needle), "{path} missing {needle}");
        }
    }
    let bash_physical =
        std::fs::read_to_string(root.join("scripts/bash/smoke-android-physical.sh")).unwrap();
    for needle in [
        "--protocol",
        "background-resume.png",
        "rotation-landscape.png",
        "rotation-portrait.png",
        "force-stop-relaunch.png",
        "protocol_automated",
    ] {
        assert!(
            bash_physical.contains(needle),
            "smoke-android-physical.sh missing protocol check {needle}"
        );
    }
    let docs = std::fs::read_to_string(root.join("docs/operations/android-physical-validation.md"))
        .unwrap();
    for required in [
        "spec 0675",
        "spec 0679",
        "smoke-android-physical.sh",
        "SM-X230",
        "physical-smoke-captured",
        "manual_protocol_pending",
        "remaining manual checks",
        "TalkBack",
        "spec 0680",
        "talkback-actions.log",
        "talkback-enabled.xml",
        "talkback-block-focus.png",
        "final-unicode-committed.png",
        "conflict4-after-reconnect.png",
        "history-restored-restart.png",
        "restored-server-tablet.png",
    ] {
        assert!(
            docs.contains(required),
            "android physical docs missing {required}"
        );
    }
    let readiness =
        std::fs::read_to_string(root.join("docs/operations/android-release-readiness.md")).unwrap();
    assert!(readiness.contains("spec 0675") || readiness.contains("Spec 0675"));
    assert!(readiness.contains("0679") || readiness.contains("Spec 0679"));
    let java =
        std::fs::read_to_string(root.join("android/java/com/ionofnotes/app/IonActivity.java"))
            .unwrap();
    for required in [
        "extends NativeActivity",
        "WindowInsets.Type.systemBars()",
        "WindowInsets.Type.displayCutout()",
        "WindowInsets.Type.ime()",
        "onInsetsChanged",
        "IonInputConnection",
        "onImePreedit",
        "onImeCommit",
        "onImeBackspace",
        "externalFilesDirFromNative",
        "SOFT_INPUT_STATE_HIDDEN",
    ] {
        assert!(
            java.contains(required),
            "IonActivity.java missing {required}"
        );
    }
    let android_rs = std::fs::read_to_string(root.join("src/android.rs")).unwrap();
    for required in [
        "Java_com_ionofnotes_app_IonActivity_onInsetsChanged",
        "Java_com_ionofnotes_app_IonActivity_onImePreedit",
        "Java_com_ionofnotes_app_IonActivity_onImeCommit",
        "Java_com_ionofnotes_app_IonActivity_onImeBackspace",
        "safe_area_insets",
        "external_files_dir",
        "keyboard_visible",
        "resume_saved_server",
    ] {
        assert!(
            android_rs.contains(required),
            "src/android.rs missing {required}"
        );
    }
    let app = std::fs::read_to_string(root.join("src/ui/app.rs")).unwrap();
    assert!(app.contains("raw_input_hook") && app.contains("safe_area_insets"));
    assert!(app.contains("show_keyboard_if_requested"));
    assert!(app.contains("request_keyboard"));
    let settings = std::fs::read_to_string(root.join("src/ui/apply/settings.rs")).unwrap();
    assert!(settings.contains("external_files_dir"));
    let blocks = std::fs::read_to_string(root.join("src/ui/render/content/blocks.rs")).unwrap();
    assert!(blocks.contains("take_keyboard_opened"));
    let manifest = std::fs::read_to_string(root.join("android/AndroidManifest.xml")).unwrap();
    assert!(manifest.contains("com.ionofnotes.app.IonActivity"));
    assert!(manifest.contains("android:hasCode=\"true\""));
    for build_script in [
        "scripts/bash/build-android.sh",
        "scripts/powershell/build-android.ps1",
    ] {
        let script = std::fs::read_to_string(root.join(build_script)).unwrap();
        for required in ["javac", "classes.dex", "IonActivity.java"] {
            assert!(
                script.contains(required),
                "{build_script} missing {required}"
            );
        }
    }
}

#[test]
fn platform_capabilities_separate_desktop_and_android() {
    let desktop = Platform::Desktop.capabilities();
    assert!(desktop.file_dialogs);
    assert!(desktop.clipboard_images);
    assert!(desktop.clipboard_text);
    assert!(desktop.external_video_player);
    assert!(desktop.native_credential_store);
    assert!(desktop.custom_window_chrome);
    assert!(desktop.keyboard_shortcuts);
    assert!(!desktop.touch_input);
    assert!(!desktop.soft_keyboard);

    let android = Platform::Android.capabilities();
    assert!(!android.file_dialogs);
    assert!(!android.clipboard_images);
    assert!(!android.clipboard_text);
    assert!(!android.external_video_player);
    assert!(!android.native_credential_store);
    assert!(!android.custom_window_chrome);
    assert!(!android.keyboard_shortcuts);
    assert!(android.touch_input);
    assert!(android.soft_keyboard);

    let input = InputProfile::for_platform(Platform::Android);
    assert!(input.touch);
    assert!(input.soft_keyboard);
    assert!(!input.physical_keyboard);
    assert!(input.screen_reader);
    assert_eq!(MIN_TOUCH_TARGET, 44.0);
    let expected = if cfg!(target_os = "android") {
        Platform::Android
    } else {
        Platform::Desktop
    };
    assert_eq!(Platform::current(), expected);
    let platform = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/platform.rs"),
    )
    .unwrap();
    assert!(platform.contains("Platform::current().capabilities()"));
    for capability in [
        "file_dialogs",
        "clipboard_images",
        "clipboard_text",
        "external_video_player",
    ] {
        assert!(
            platform.contains(&format!("capabilities().{capability}"))
                || platform.contains(&format!(".{capability}")),
            "ui/platform.rs does not guard {capability}"
        );
    }
}

#[test]
fn android_capability_table_matches_platform_capabilities() {
    let docs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/operations/android-build.md"),
    )
    .unwrap();
    let section = docs
        .split_once("## Platform capabilities")
        .and_then(|(_, rest)| rest.split_once("\n## "))
        .map(|(section, _)| section)
        .expect("capability table section");
    let mut rows = std::collections::BTreeMap::new();
    for line in section.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("| ") {
            continue;
        }
        let cells: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        if cells.len() < 4 || cells[1] == "Capability" || cells[1].starts_with("---") {
            continue;
        }
        let parse = |value: &str| match value.split_whitespace().next() {
            Some("yes") => true,
            Some("no") => false,
            other => panic!("non-boolean capability value: {other:?} in {line}"),
        };
        rows.insert(cells[1].to_string(), (parse(cells[2]), parse(cells[3])));
    }
    let desktop = Platform::Desktop.capabilities();
    let android = Platform::Android.capabilities();
    let desktop_profile = InputProfile::for_platform(Platform::Desktop);
    let android_profile = InputProfile::for_platform(Platform::Android);
    let expected = [
        ("File dialogs", desktop.file_dialogs, android.file_dialogs),
        (
            "Clipboard images",
            desktop.clipboard_images,
            android.clipboard_images,
        ),
        (
            "Clipboard text",
            desktop.clipboard_text,
            android.clipboard_text,
        ),
        (
            "External video player",
            desktop.external_video_player,
            android.external_video_player,
        ),
        (
            "Native credential store",
            desktop.native_credential_store,
            android.native_credential_store,
        ),
        (
            "Custom window chrome",
            desktop.custom_window_chrome,
            android.custom_window_chrome,
        ),
        (
            "Keyboard shortcuts",
            desktop.keyboard_shortcuts,
            android.keyboard_shortcuts,
        ),
        (
            "Physical keyboard",
            desktop_profile.physical_keyboard,
            android_profile.physical_keyboard,
        ),
        ("Touch input", desktop.touch_input, android.touch_input),
        (
            "Soft keyboard",
            desktop.soft_keyboard,
            android.soft_keyboard,
        ),
        (
            "Screen reader",
            desktop_profile.screen_reader,
            android_profile.screen_reader,
        ),
    ];
    assert_eq!(
        rows.len(),
        expected.len(),
        "capability table rows: {rows:?}"
    );
    for (label, desktop_value, android_value) in expected {
        assert_eq!(
            rows.get(label),
            Some(&(desktop_value, android_value)),
            "capability table row {label} disagrees with PlatformCapabilities/InputProfile"
        );
    }
    assert!(!android.keyboard_shortcuts);
    assert!(!android_profile.physical_keyboard);
    assert!(android_profile.screen_reader);
}

#[test]
fn application_data_directory_is_prepared_and_validated() {
    let root = common::temp_dir("android-data-directory");
    let data = root.join("app-data");
    prepare_data_directory(&data).expect("create data directory");
    assert!(data.is_dir());
    prepare_data_directory(&data).expect("existing data directory is reusable");
    let (workspace, collab) = profile_paths(&data);
    assert!(workspace.ends_with("ion-of-notes/workspace.json"));
    assert!(collab.ends_with("ion-of-notes/collab.json"));

    let blocked = root.join("blocked-data");
    std::fs::write(&blocked, b"not a directory").unwrap();
    assert_eq!(
        prepare_data_directory(&blocked).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    #[cfg(unix)]
    {
        let target = root.join("real-data");
        std::fs::create_dir_all(&target).unwrap();
        let link = root.join("linked-data");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(
            prepare_data_directory(&link).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn android_lifecycle_policy_requires_flush_before_background_or_termination() {
    for platform in [Platform::Desktop, Platform::Android] {
        assert_eq!(
            lifecycle_action(LifecycleEvent::Background, true, platform),
            LifecycleAction::FlushPending
        );
        assert_eq!(
            lifecycle_action(LifecycleEvent::Terminate, true, platform),
            LifecycleAction::FlushPending
        );
        assert_eq!(
            lifecycle_action(LifecycleEvent::Foreground, true, platform),
            LifecycleAction::None
        );
        assert_eq!(
            lifecycle_action(LifecycleEvent::Background, false, platform),
            LifecycleAction::None
        );
    }
}

#[test]
fn physical_device_validation_protocol_covers_release_blockers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let protocol =
        std::fs::read_to_string(root.join("docs/operations/android-physical-validation.md"))
            .unwrap();
    let lower = protocol.to_lowercase();
    for required in [
        "physical tablet",
        "adb",
        "ime",
        "preedit",
        "ipa",
        "constructed script",
        "talkback",
        "accessibility",
        "rotation",
        "44",
        "background",
        "foreground",
        "unacknowledged",
        "force-stop",
        "reconnect",
        "https",
        "logcat",
        "screencap",
        "evidence",
        "deferred",
    ] {
        assert!(
            lower.contains(required),
            "physical Android validation protocol is missing {required}"
        );
    }
    assert!(protocol.contains("docs/operations/android-release-readiness.md"));
    let matrix =
        std::fs::read_to_string(root.join("docs/operations/android-release-readiness.md")).unwrap();
    assert!(matrix.contains("android-physical-validation.md"));
    assert!(protocol.contains("docs/operations/android-release-readiness.md"));
    assert!(
        matrix.contains("**Partial — physical protocol and TalkBack verified; independent audit remains a release blocker**")
    );
}

#[test]
fn android_release_readiness_matrix_keeps_runtime_pending_honest() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let matrix =
        std::fs::read_to_string(root.join("docs/operations/android-release-readiness.md")).unwrap();
    let matrix_lower = matrix.to_lowercase();
    for phrase in ["build verified", "runtime verified", "pending"] {
        assert!(
            matrix_lower.contains(phrase),
            "readiness matrix is missing {phrase}"
        );
    }
    for (row, readiness) in [
        (
            "4 | Emulator launch and first frame",
            "**Runtime verified**",
        ),
        (
            "5 | Editing and persistence after restart",
            "**Runtime verified**",
        ),
        (
            "6 | Lifecycle pause/resume and recovery",
            "**Runtime verified** for resume, background flush and force-stop durability",
        ),
        (
            "7 | Touch, soft keyboard, accessibility and density on device",
            "**Runtime verified** for touch, soft keyboard, IME insets/rotation and TalkBack",
        ),
        (
            "8 | Real-device validation and release approval",
            "**Partial — physical protocol and TalkBack verified; independent audit remains a release blocker**",
        ),
    ] {
        assert!(
            matrix.contains(&format!("| {row} | {readiness}")),
            "readiness matrix must record {readiness} for {row}"
        );
    }
    assert!(matrix.contains("Android release approval remains pending."));
    let build = std::fs::read_to_string(root.join("docs/operations/android-build.md")).unwrap();
    assert!(build.contains("android-release-readiness.md"));
}

#[test]
fn android_talkback_bridge_and_physical_evidence_are_guarded() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("accesskit_android"));
    assert!(cargo.contains("embedded-dex"));
    let java =
        std::fs::read_to_string(root.join("android/java/com/ionofnotes/app/IonActivity.java"))
            .unwrap();
    assert!(java.contains("accessibilityHostView"));
    assert!(java.contains("IMPORTANT_FOR_ACCESSIBILITY_YES"));
    let android_rs = std::fs::read_to_string(root.join("src/android.rs")).unwrap();
    for required in [
        "InjectingAdapter",
        "ensure_accessibility_bridge",
        "drain_accessibility_actions",
        "update_accessibility_tree",
        "AndroidActivationHandler",
        "AndroidActionHandler",
        "if ctx.egui_wants_keyboard_input() && take_keyboard_request()",
    ] {
        assert!(
            android_rs.contains(required),
            "src/android.rs missing TalkBack bridge piece {required}"
        );
    }
    let accessibility = std::fs::read_to_string(root.join("src/ui/accessibility.rs")).unwrap();
    for required in [
        "Role::MultilineTextInput",
        "Role::CheckBox",
        "Role::Status",
        "Role::Dialog",
        "Target::SelectPage",
        "Target::OpenSettings",
        "Action::SetValue",
        "accessibility_first_run",
        "accessibility_onboarding",
        "accessibility_settings",
    ] {
        assert!(
            accessibility.contains(required),
            "src/ui/accessibility.rs missing {required}"
        );
    }
    let app = std::fs::read_to_string(root.join("src/ui/app.rs")).unwrap();
    assert!(app.contains("ensure_accessibility_bridge"));
    assert!(app.contains("drain_accessibility_actions"));
    assert!(app.contains("update_accessibility_tree"));
    let protocol =
        std::fs::read_to_string(root.join("docs/operations/android-physical-validation.md"))
            .unwrap();
    for required in [
        "spec 0680",
        "talkback-enabled.png",
        "talkback-enabled.xml",
        "talkback-actions.log",
        "talkback-block-focus.png",
        "talkback-status.txt",
        "independent third-party cryptographic audit",
    ] {
        assert!(
            protocol.contains(required),
            "android physical validation docs missing {required}"
        );
    }
    let readiness =
        std::fs::read_to_string(root.join("docs/operations/android-release-readiness.md")).unwrap();
    assert!(readiness.contains("spec 0680") || readiness.contains("Spec 0680"));
    assert!(readiness.contains("independent audit remains a release blocker"));
    assert!(!readiness.contains("TalkBack blocked"));
}

#[test]
fn android_profile_recovers_after_session_reopen() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::DesktopSession;
    use ion_of_notes::model::PageDraft;

    let root = common::temp_dir("android-profile-reopen");
    prepare_data_directory(&root).expect("data directory");
    let (workspace_path, collab_path) = profile_paths(&root);
    let session = DesktopSession::new(workspace_path.clone(), collab_path.clone());
    let mut local = session.open_local();
    assert!(local.error.is_none());
    let page = local
        .client
        .create_page_v2(&PageDraft {
            title: "Tablet recovery note".into(),
            icon: "T".into(),
            parent: None,
        })
        .expect("create page");
    if let DesktopApi::Local(server) = local.client.api_mut() {
        server.flush_persistence().expect("flush local profile");
    }
    let page_id = page.id.clone();
    drop(local);

    let reopened = DesktopSession::new(workspace_path, collab_path).open_local();
    assert!(reopened.error.is_none());
    let restored = reopened
        .workspace
        .page(&page_id)
        .expect("page persisted across reopen");
    assert_eq!(restored.title, "Tablet recovery note");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn android_profile_preserves_a_corrupt_durable_document_on_reopen() {
    use ion_of_notes::app::desktop_session::DesktopSession;

    let root = common::temp_dir("android-profile-corrupt");
    prepare_data_directory(&root).expect("data directory");
    let (workspace_path, collab_path) = profile_paths(&root);
    std::fs::create_dir_all(workspace_path.parent().unwrap()).unwrap();
    std::fs::write(&workspace_path, b"{not valid workspace json").unwrap();
    let original = std::fs::read(&workspace_path).unwrap();
    let session = DesktopSession::new(workspace_path.clone(), collab_path);
    let local = session.open_local();
    assert!(
        local.error.is_some(),
        "a corrupt durable document must open as a read-only fallback"
    );
    assert_eq!(
        local.storage_mode(),
        ion_of_notes::app::desktop_session::DesktopStorageMode::Temporary {
            reason: local.error.as_ref().unwrap().to_string(),
            can_start_new_profile: false,
        }
    );
    assert_eq!(
        std::fs::read(&workspace_path).unwrap(),
        original,
        "reopening must not overwrite the corrupt document"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn android_physical_edit_protocol_script_covers_pending_recovery_and_conflict() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script =
        std::fs::read_to_string(root.join("scripts/android_physical_edit_protocol.py")).unwrap();
    for required in [
        "--serial",
        "--apk",
        "--server-binary",
        "R33Pend1",
        "R33Bg1",
        "R33Off1",
        "R33Remote1",
        "KEYCODE_HOME",
        "force-stop",
        "uiautomator",
        "tesseract",
        "screencap",
        "adb reverse",
        "pending_edit_persisted",
        "pending_edit_visible_after_relaunch",
        "background_edit_visible_after_resume",
        "offline_edit_queued_locally",
        "offline_conflict_merged_on_server",
        "offline_conflict_merged_in_ui",
        "merged_result_survives_relaunch",
        "logcat_clean",
        "summary.json",
        "TcpProxy",
        "socket.SHUT_RDWR",
    ] {
        assert!(
            script.contains(required),
            "android physical edit protocol script missing {required}"
        );
    }
    let docs = std::fs::read_to_string(root.join("docs/operations/android-physical-validation.md"))
        .unwrap();
    for required in [
        "spec 0854",
        "android_physical_edit_protocol.py",
        "R33Pend1",
        "R33Off1",
        "R33Remote1",
        "skipped or unrun",
    ] {
        assert!(
            docs.contains(required),
            "android physical validation docs missing {required}"
        );
    }
}
