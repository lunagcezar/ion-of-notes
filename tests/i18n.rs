//! Locale completeness and translation lookup tests (spec-028).

use ion_of_notes::i18n;
use std::collections::HashSet;
use std::path::Path;

static LOCALE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn video_viewer_localizes_file_errors_and_preserves_the_detail() {
    let _guard = LOCALE.lock().unwrap_or_else(|error| error.into_inner());
    for (locale, expected) in [
        ("en", "Could not read the video. denied"),
        ("pt-BR", "Não foi possível ler o vídeo. denied"),
        ("eo", "Ne eblis legi la filmeton. denied"),
    ] {
        i18n::set_locale(locale);
        assert_eq!(
            i18n::t_arg("video_read_failed", "detail", "denied"),
            expected
        );
    }
    i18n::set_locale("en");
}

#[test]
fn video_media_messages_translate_in_all_locales() {
    let _guard = LOCALE.lock().unwrap_or_else(|error| error.into_inner());
    for locale in ["en", "pt-BR", "eo"] {
        i18n::set_locale(locale);
        for (key, argument, detail) in [
            ("video_read_failed", "detail", "denied"),
            ("video_upload_failed", "detail", "timeout"),
            ("video_stage_failed", "detail", "read-only"),
            ("video_start_failed", "detail", "no thread"),
        ] {
            let message = i18n::t_arg(key, argument, detail);
            assert_ne!(message, key, "{locale}: missing translation for {key}");
            assert!(message.contains(detail), "{locale}: {message}");
        }
        let size = i18n::t_arg("video_size_mb", "size", "2.5");
        assert!(size.contains("2.5"), "{locale}: {size}");
        let unavailable = i18n::t("video_player_unavailable");
        assert_ne!(
            unavailable, "video_player_unavailable",
            "{locale}: missing translation for video_player_unavailable"
        );
    }
    i18n::set_locale("en");
}

fn keys(path: &str) -> HashSet<String> {
    let text = std::fs::read_to_string(Path::new(path)).unwrap();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || !line.contains(':') {
                return None;
            }
            Some(line.split_once(':').unwrap().0.trim().to_string())
        })
        .filter(|key| !matches!(key.as_str(), "en" | "pt-BR" | "eo"))
        .collect()
}

#[test]
fn every_english_key_exists_in_all_locales() {
    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");

    let missing_pt: Vec<_> = en.difference(&pt).cloned().collect();
    let missing_eo: Vec<_> = en.difference(&eo).cloned().collect();
    assert!(missing_pt.is_empty(), "missing pt-BR keys: {missing_pt:?}");
    assert!(missing_eo.is_empty(), "missing eo keys: {missing_eo:?}");
}

#[test]
fn translations_switch_with_the_locale() {
    let _guard = LOCALE.lock().unwrap();
    i18n::set_locale("en");
    assert_eq!(i18n::t("library"), "Library");
    assert_eq!(i18n::current_locale(), "en");

    #[cfg(feature = "desktop")]
    let english_emoji = {
        let emoji = ion_of_notes::ui::EMOJI
            .iter()
            .find(|entry| entry.glyph == "😍")
            .unwrap();
        (emoji, ion_of_notes::ui::localized_name(emoji))
    };
    i18n::set_locale("pt-BR");
    #[cfg(feature = "desktop")]
    assert_ne!(
        ion_of_notes::ui::localized_name(english_emoji.0),
        english_emoji.1
    );
    assert_eq!(i18n::t("library"), "Biblioteca");
    assert_eq!(
        i18n::t_arg(
            "server_status_connected_to",
            "endpoint",
            "http://localhost:8787"
        ),
        "Conectado a http://localhost:8787"
    );
    assert_eq!(i18n::label_for("pt-BR"), "Português (Brasil)");
    assert_eq!(
        i18n::ui_text("Choose a theme for this device."),
        "Escolha um tema para este dispositivo."
    );
    assert_eq!(i18n::ui_text("Server URL"), "URL do servidor");
    assert_eq!(
        i18n::ui_text("Unknown application copy"),
        "Unknown application copy"
    );

    i18n::set_locale("eo");
    assert_eq!(i18n::t("library"), "Biblioteko");
    assert_eq!(
        i18n::t_arg("server_status_connected_to", "endpoint", "%{endpoint}"),
        "Konektita al %{endpoint}"
    );
    assert_eq!(i18n::t("server_status_connecting"), "Konektante…");
    assert_eq!(
        i18n::ui_text("Spellchecker languages"),
        "Lingvoj de la literumilo"
    );

    i18n::set_locale("unknown");
    assert_eq!(i18n::current_locale(), "en");
    assert_eq!(i18n::t("library"), "Library");
}

#[test]
fn desktop_ui_literals_have_explicit_keys_in_all_locales() {
    fn visit(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
        let mut entries = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                visit(&path, files);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                files.push(path);
            }
        }
    }

    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");
    let mut files = Vec::new();
    visit(Path::new("src/ui"), &mut files);
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap();
        let mut rest = source.as_str();
        while let Some((_, after)) = rest.split_once("ui_text(\"") {
            let Some((text, tail)) = after.split_once('"') else {
                break;
            };
            rest = tail;
            let normalized = text
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join("_")
                .to_ascii_lowercase();
            let key = format!("ui_{normalized}");
            for (locale, catalog) in [("en", &en), ("pt-BR", &pt), ("eo", &eo)] {
                assert!(
                    catalog.contains(&key),
                    "{}: missing {locale} key {key} for {text:?}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn account_and_notification_settings_copy_is_localized_and_catalogued() {
    let _guard = LOCALE.lock().unwrap_or_else(|error| error.into_inner());
    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");
    // These source keys are passed to `setting_row`, which owns their
    // single `ui_text` translation boundary (spec-448).
    let setting_row_copy = [
        "Local profile",
        "Sign in to manage a server account.",
        "This owner account administers the workspace.",
        "You are using the local workspace.",
        "This device",
        "Other session",
        "Resend is configured on your server. Send a test email to check delivery.",
        "Configured",
        "Checking email delivery on your server.",
        "Checking.",
        "Sign in to a self-hosted server to receive notification email.",
        "Sign-in required",
        "Ask your server administrator to configure RESEND_API_KEY and ION_OF_NOTES_EMAIL_FROM.",
        "Setup required",
        "This digest is paused by your workspace policy.",
        "Waiting for the email provider.",
        "The provider accepted the message. Check your inbox.",
        "The provider rejected the message. Check the sender and server credentials.",
        "The provider did not confirm the request.",
    ];
    let mut copies = Vec::new();
    for path in [
        "src/ui/dialogs/settings_pages/account.rs",
        "src/ui/dialogs/settings_pages/notifications.rs",
    ] {
        let source = std::fs::read_to_string(path).unwrap();
        let mut remaining = Vec::new();
        let bytes = source.as_bytes();
        let mut index = 0usize;
        while index < bytes.len() {
            if bytes[index] != b'"' {
                index += 1;
                continue;
            }
            let start = index;
            index += 1;
            let mut literal = String::new();
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    literal.push(bytes[index + 1] as char);
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    literal.push(bytes[index] as char);
                    index += 1;
                }
            }
            if source[..start].trim_end().ends_with("ui_text(")
                || setting_row_copy.contains(&literal.as_str())
            {
                copies.push((path, literal));
            } else {
                remaining.push(literal);
            }
        }
        for technical in remaining {
            assert!(
                matches!(
                    technical.as_str(),
                    "" | "profile"
                        | "change_profile_photo"
                        | "email"
                        | "delete_account"
                        | "devices"
                        | "user_id"
                        | "confirm_account_deletion"
                        | "email_digest"
                        | "email_page_updates"
                        | "email_delivery"
                        | "email_test"
                        | "push_comments"
                        | "in_app"
                        | "test_notification"
                        | "email_activity"
                ),
                "{path}: raw UI copy literal remains: {technical:?}"
            );
        }
    }
    for source in setting_row_copy {
        assert!(
            copies.iter().any(|(_, literal)| literal == source),
            "expected setting_row copy source {source:?}"
        );
    }
    assert!(copies.len() >= 30, "expected settings copy literals");
    for (path, literal) in &copies {
        let normalized = literal
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase();
        let key = format!("ui_{normalized}");
        for (locale, catalog) in [("en", &en), ("pt-BR", &pt), ("eo", &eo)] {
            assert!(
                catalog.contains(&key),
                "{path}: missing {locale} key {key} for {literal:?}"
            );
        }
        for locale in ["pt-BR", "eo"] {
            i18n::set_locale(locale);
            assert_ne!(
                i18n::ui_text(literal),
                *literal,
                "{locale}: {literal:?} stayed English"
            );
        }
    }
    i18n::set_locale("en");
}

#[test]
fn server_settings_copy_is_localized_and_catalogued() {
    let _guard = LOCALE.lock().unwrap_or_else(|error| error.into_inner());
    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");
    let source_keys = [
        "Self-hosted server",
        "Connect to a running --serve instance. The password is sent only to that server and is not stored.",
        "Server URL",
        "Email",
        "Password",
        "Create an account for an invited email",
        "Invitation token (inv_...)",
        "Change password",
        "Current password",
        "New password (8+ characters)",
        "Repeat the new password",
        "Reset a member password (owner)",
        "Member email",
        "Reset member password",
        "Connected",
        "Disconnect and use local workspace",
        "Connecting...",
        "Connect",
        "Tip: start the server with `--serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3`.",
        "Changing password...",
        "Resetting member password...",
        "Creating account...",
    ];
    let source = std::fs::read_to_string("src/ui/dialogs/settings_pages/server.rs").unwrap();
    let mut remaining = Vec::new();
    let bytes = source.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        let mut literal = String::new();
        while index < bytes.len() {
            if bytes[index] == b'\\' && index + 1 < bytes.len() {
                literal.push(bytes[index + 1] as char);
                index += 2;
            } else if bytes[index] == b'"' {
                index += 1;
                break;
            } else {
                literal.push(bytes[index] as char);
                index += 1;
            }
        }
        let translated = source[..start].trim_end().ends_with("ui_text(")
            || source_keys.contains(&literal.as_str());
        if !translated {
            remaining.push(literal);
        }
    }
    for technical in remaining {
        assert!(
            matches!(
                technical.as_str(),
                "" | "http://127.0.0.1:8787" | "owner@workspace.local" | "member@workspace.local"
            ),
            "server settings raw UI copy remains: {technical:?}"
        );
    }
    let action_source = std::fs::read_to_string("src/ui/account_operations.rs").unwrap();
    for pending in [
        "Changing password...",
        "Resetting member password...",
        "Creating account...",
    ] {
        assert!(
            action_source.contains(pending),
            "account operation controller is missing pending label {pending:?}"
        );
    }
    for source_key in source_keys {
        let normalized = source_key
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase();
        let key = format!("ui_{normalized}");
        for (locale, catalog) in [("en", &en), ("pt-BR", &pt), ("eo", &eo)] {
            assert!(
                catalog.contains(&key),
                "server settings missing {locale} key {key} for {source_key:?}"
            );
        }
        for locale in ["pt-BR", "eo"] {
            i18n::set_locale(locale);
            assert_ne!(
                i18n::ui_text(source_key),
                source_key,
                "{locale}: {source_key:?} stayed English"
            );
        }
    }
    i18n::set_locale("en");
}

#[test]
fn sidebar_menu_terms_exist_and_translate_in_all_locales() {
    let _guard = LOCALE.lock().unwrap();
    let en = keys("locales/en.yml");
    let pt = keys("locales/pt-BR.yml");
    let eo = keys("locales/eo.yml");
    for key in [
        "ui_add_shortcut",
        "ui_add_section",
        "ui_row_settings",
        "ui_add_tab",
        "ui_new_page",
        "ui_new_chat",
        "ui_new_meeting_note",
        "ui_new_database",
        "ui_new_agent",
        "ui_pages",
        "ui_library",
        "ui_settings",
        "ui_inbox",
        "ui_sidebar_tab",
        "ui_rename_tab",
        "ui_favorites",
        "ui_private",
        "ui_shared",
        "ui_recents",
        "ui_blank_section",
        "ui_pinned",
        "ui_chats",
        "ui_agents",
        "ui_upcoming_events",
        "ui_ai_meeting_notes",
        "ui_developer",
        "ui_default",
        "ui_optional",
        "ui_move_up",
        "ui_move_down",
        "ui_remove_shortcut",
        "ui_remove_section",
    ] {
        assert!(en.contains(key), "missing en {key}");
        assert!(pt.contains(key), "missing pt-BR {key}");
        assert!(eo.contains(key), "missing eo {key}");
    }
    i18n::set_locale("pt-BR");
    assert_eq!(i18n::ui_text("Blank section"), "Seção em branco");
    assert_eq!(i18n::ui_text("Pinned"), "Fixadas");
    assert_eq!(i18n::ui_text("Add section"), "Adicionar seção");
    assert_eq!(i18n::ui_text("Favorites"), "Favoritos");
    i18n::set_locale("eo");
    assert_eq!(i18n::ui_text("Rename tab"), "Renomi langeton");
    assert_eq!(i18n::ui_text("Upcoming events"), "Venontaj eventoj");
    i18n::set_locale("en");
}

#[test]
fn dynamic_operation_messages_translate_in_all_locales() {
    let _guard = LOCALE.lock().unwrap();
    for locale in ["en", "pt-BR", "eo"] {
        i18n::set_locale(locale);
        let one = i18n::t_plural("imported_pages_one", "imported_pages_other", 1);
        let many = i18n::t_plural("imported_pages_one", "imported_pages_other", 3);
        assert!(one.contains('1'), "{locale}: {one}");
        assert!(many.contains('3'), "{locale}: {many}");
        assert_ne!(one, many, "{locale}");
        let elapsed = i18n::t_arg("elapsed_seconds", "seconds", "31");
        assert!(elapsed.contains("31"), "{locale}: {elapsed}");
        let failed = i18n::t_arg("import_failed", "detail", "disk full");
        assert!(failed.contains("disk full"), "{locale}: {failed}");
        for key in [
            "ui_this_operation_is_taking_longer_than_expected",
            "ui_the_workspace_operation_worker_stopped",
            "ui_export_your_recovery_copy_before_reopening",
            "ui_the_selected_workspace_is_no_longer_in_the_catalog",
        ] {
            assert!(
                i18n::t(key) != key,
                "{locale}: missing translation for {key}"
            );
        }
    }
    i18n::set_locale("en");
}

#[test]
fn connection_statuses_have_explicit_keys_in_the_locale_catalog() {
    let en = keys("locales/en.yml");
    let source = include_str!("../src/ui/server_status.rs");
    for key in source
        .split('"')
        .filter(|word| word.starts_with("server_status_"))
    {
        assert!(en.contains(key), "missing source locale key {key}");
    }
}
