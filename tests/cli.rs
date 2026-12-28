//! Tests for command-line parsing (public API only).

use ion_of_notes::cli::{Args, Mode};
use std::path::PathBuf;

#[test]
fn cli_parses_native_launch_options() {
    let args = Args::parse(
        ["ion-of-notes-server", "--serve", "127.0.0.1:8787", "--tray"].map(str::to_owned),
    );
    assert!(args.tray);
    assert!(!args.login_start);
    let desktop = Args::parse(["ion-of-notes", "--login-start"].map(str::to_owned));
    assert!(desktop.login_start);
    assert!(!desktop.tray);
}

#[test]
fn cli_parses_screenshot_path() {
    let args = Args::parse(vec![
        "ion-of-notes".to_string(),
        "--screenshot".to_string(),
        "shots/now.png".to_string(),
    ]);
    assert_eq!(
        args.mode,
        Mode::Desktop {
            screenshot: Some(PathBuf::from("shots/now.png"))
        }
    );
}

#[test]
fn cli_parses_serve_flag() {
    let args = Args::parse(vec![
        "ion-of-notes".to_string(),
        "--serve".to_string(),
        "127.0.0.1:8787".to_string(),
    ]);
    assert_eq!(
        args.mode,
        Mode::Serve {
            addr: "127.0.0.1:8787".to_string()
        }
    );
}

#[test]
fn cli_defaults_to_plain_desktop() {
    let args = Args::parse(vec!["ion-of-notes".to_string()]);
    assert_eq!(args.mode, Mode::Desktop { screenshot: None });
    assert_eq!(args.database, None);
}

#[test]
fn cli_parses_remote_server_and_token() {
    let args = Args::parse(vec![
        "ion-of-notes".to_string(),
        "--server".to_string(),
        "http://127.0.0.1:8787".to_string(),
        "--token".to_string(),
        "secret-token".to_string(),
    ]);
    assert_eq!(args.server, Some("http://127.0.0.1:8787".to_string()));
    assert_eq!(args.token, Some("secret-token".to_string()));
}

#[test]
fn cli_parses_a_database_path() {
    let args = Args::parse(vec![
        "ion-of-notes".to_string(),
        "--serve".to_string(),
        "127.0.0.1:8787".to_string(),
        "--database".to_string(),
        "data/workspace.sqlite3".to_string(),
    ]);
    assert_eq!(
        args.mode,
        Mode::Serve {
            addr: "127.0.0.1:8787".to_string()
        }
    );
    assert_eq!(args.database, Some(PathBuf::from("data/workspace.sqlite3")));
}

#[test]
fn cli_parses_operational_modes() {
    assert_eq!(
        Args::parse(vec![
            "ion-of-notes-server".to_string(),
            "--preflight".to_string()
        ])
        .mode,
        Mode::Preflight
    );
    assert_eq!(
        Args::parse(vec![
            "ion-of-notes-server".to_string(),
            "--backup".to_string(),
            "live.sqlite3".to_string(),
            "backup.sqlite3".to_string(),
        ])
        .mode,
        Mode::Backup {
            source: PathBuf::from("live.sqlite3"),
            destination: PathBuf::from("backup.sqlite3"),
        }
    );
    assert_eq!(
        Args::parse(vec![
            "ion-of-notes-server".to_string(),
            "--restore".to_string(),
            "backup.sqlite3".to_string(),
            "fresh.sqlite3".to_string(),
        ])
        .mode,
        Mode::Restore {
            backup: PathBuf::from("backup.sqlite3"),
            target: PathBuf::from("fresh.sqlite3"),
        }
    );
}
