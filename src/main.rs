//! Entry point: desktop window (default or `--screenshot`) or `--serve`.

use ion_of_notes::app;
use ion_of_notes::cli::{Args, Mode};
use ion_of_notes::ops;
use ion_of_notes::ui::IonOfNotesApp;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse(std::env::args());
    let server = args.server.clone();
    let token = args.token.clone();
    match args.mode {
        Mode::Serve { addr } => {
            // SQLite is opt-in; JSON remains the default local adapter.
            app::serve(&addr, args.database)?;
            Ok(())
        }
        Mode::Desktop { screenshot } => {
            let options = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default()
                    .with_inner_size([1322.0, 861.0])
                    .with_min_inner_size([900.0, 600.0])
                    .with_title("ion-of-notes")
                    // The window frame (tab strip + minimize/maximize/close) is
                    // already drawn in Rust by `ui::render::render_title_bar`.
                    // Asking the OS for decorations too would show two frames.
                    .with_decorations(false),
                ..Default::default()
            };
            let creator: eframe::AppCreator<'_> =
                Box::new(move |cc: &eframe::CreationContext<'_>| {
                    let mut app = match (server.as_deref(), token.as_deref()) {
                        (Some(server), Some(token)) => {
                            let mut app = IonOfNotesApp::new(cc, screenshot);
                            app.connect_server_with_token(server.to_string(), token.to_string());
                            app
                        }
                        (Some(server), None) => {
                            let mut app = IonOfNotesApp::new(cc, screenshot);
                            app.restore_server_session(server.to_string());
                            app
                        }
                        (None, Some(_)) => {
                            return Err(std::io::Error::other("--token requires --server").into());
                        }
                        _ => {
                            let resume = screenshot.is_none();
                            let mut app = IonOfNotesApp::new(cc, screenshot);
                            if resume {
                                app.resume_saved_server();
                            }
                            app
                        }
                    };
                    #[cfg(any(windows, target_os = "linux"))]
                    app.attach_native_launcher(&cc.egui_ctx, args.login_start);
                    Ok(Box::new(app))
                });
            eframe::run_native("ion-of-notes", options, creator)?;
            Ok(())
        }
        Mode::Preflight => {
            let vars: std::collections::BTreeMap<String, String> = std::env::vars().collect();
            match ops::preflight_config(&vars) {
                Ok(()) => println!("preflight ok"),
                Err(errors) => {
                    for error in errors {
                        eprintln!("preflight error: {error}");
                    }
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        Mode::Backup {
            source,
            destination,
        } => {
            ops::backup_sqlite(&source, &destination)?;
            println!("backup written: {}", destination.display());
            Ok(())
        }
        Mode::Restore { backup, target } => {
            ops::restore_sqlite(&backup, &target)?;
            println!("restore verified: {}", target.display());
            Ok(())
        }
        Mode::BackupWorkspace {
            database,
            uploads,
            destination,
        } => {
            ops::backup_workspace(&database, &uploads, &destination)?;
            println!("workspace backup written: {}", destination.display());
            Ok(())
        }
        Mode::RestoreWorkspace {
            bundle,
            destination,
        } => {
            ops::restore_workspace(&bundle, &destination)?;
            println!("workspace restored: {}", destination.display());
            Ok(())
        }
        Mode::VerifyResticBackup => {
            let config = ops::ResticDrillConfig::from_env()?;
            match ops::run_restic_restore_drill(&config) {
                Ok(report) => {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                    Ok(())
                }
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            }
        }
    }
}
