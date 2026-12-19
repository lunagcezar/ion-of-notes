//! Server-only entry point for containers and headless deployments.
//!
//! Build it with `--no-default-features` to omit eframe/egui/wgpu:
//! `cargo build --release --no-default-features --bin ion-of-notes-server`.

use ion_of_notes::app;
use ion_of_notes::cli::{Args, Mode};
use ion_of_notes::ops;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse(std::env::args());
    match args.mode {
        Mode::Serve { addr } => app::serve(&addr, args.database)?,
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
        }
        Mode::Backup {
            source,
            destination,
        } => {
            ops::backup_sqlite(&source, &destination)
                .map_err(|error| std::io::Error::other(format!("backup failed: {error}")))?;
            println!("backup written: {}", destination.display());
        }
        Mode::Restore { backup, target } => {
            ops::restore_sqlite(&backup, &target)
                .map_err(|error| std::io::Error::other(format!("restore failed: {error}")))?;
            println!("restore verified: {}", target.display());
        }
        Mode::BackupWorkspace {
            database,
            uploads,
            destination,
        } => {
            ops::backup_workspace(&database, &uploads, &destination)?;
            println!("workspace backup written: {}", destination.display());
        }
        Mode::RestoreWorkspace {
            bundle,
            destination,
        } => {
            ops::restore_workspace(&bundle, &destination)?;
            println!("workspace restored: {}", destination.display());
        }
        other => {
            eprintln!(
                "usage: ion-of-notes-server --serve <addr> [--database <path>]\n\
                 \x20      ion-of-notes-server --preflight\n\
                 \x20      ion-of-notes-server --backup <source.sqlite3> <destination.sqlite3>\n\
                 \x20      ion-of-notes-server --restore <backup.sqlite3> <fresh-target.sqlite3>\n\
                 \x20      ion-of-notes-server --backup-workspace <source.sqlite3> <uploads-dir> <fresh-bundle-dir>\n\
                 \x20      ion-of-notes-server --restore-workspace <bundle-dir> <fresh-data-dir>"
            );
            let _ = other;
            std::process::exit(2);
        }
    }
    Ok(())
}
