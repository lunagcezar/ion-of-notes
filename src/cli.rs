//! Command-line parsing for the desktop app.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Desktop {
        screenshot: Option<PathBuf>,
    },
    Serve {
        addr: String,
    },
    /// Validate deployment configuration from the process environment.
    Preflight,
    /// Create a consistent SQLite backup (`--backup <source> <destination>`).
    Backup {
        source: PathBuf,
        destination: PathBuf,
    },
    /// Restore a verified SQLite backup to a fresh path (`--restore <backup> <target>`).
    Restore {
        backup: PathBuf,
        target: PathBuf,
    },
    /// Capture an offline SQLite workspace and its upload bodies.
    BackupWorkspace {
        database: PathBuf,
        uploads: PathBuf,
        destination: PathBuf,
    },
    /// Recover an entire workspace into a fresh data directory.
    RestoreWorkspace {
        bundle: PathBuf,
        destination: PathBuf,
    },
    /// Restore and verify a Restic snapshot into temporary directories.
    VerifyResticBackup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub mode: Mode,
    /// Optional SQLite database for `--serve`; JSON remains the fallback.
    pub database: Option<PathBuf>,
    /// Optional remote server URL for the desktop (`--server`).
    pub server: Option<String>,
    /// Bearer token paired with `--server`.
    pub token: Option<String>,
    pub tray: bool,
    pub login_start: bool,
}

impl Args {
    /// Parse an argv-like iterator (the first item is the program name).
    pub fn parse<I: IntoIterator<Item = String>>(iter: I) -> Self {
        let mut mode = Mode::Desktop { screenshot: None };
        let mut database = None;
        let mut server = None;
        let mut token = None;
        let mut tray = false;
        let mut login_start = false;
        let mut args = iter.into_iter();
        args.next();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--tray" => tray = true,
                "--login-start" => login_start = true,
                "--screenshot" => {
                    if let Some(path) = args.next() {
                        mode = Mode::Desktop {
                            screenshot: Some(PathBuf::from(path)),
                        };
                    }
                }
                "--serve" => {
                    if let Some(addr) = args.next() {
                        mode = Mode::Serve { addr };
                    }
                }
                "--preflight" => {
                    mode = Mode::Preflight;
                }
                "--backup" => {
                    if let (Some(source), Some(destination)) = (args.next(), args.next()) {
                        mode = Mode::Backup {
                            source: PathBuf::from(source),
                            destination: PathBuf::from(destination),
                        };
                    }
                }
                "--restore" => {
                    if let (Some(backup), Some(target)) = (args.next(), args.next()) {
                        mode = Mode::Restore {
                            backup: PathBuf::from(backup),
                            target: PathBuf::from(target),
                        };
                    }
                }
                "--backup-workspace" => {
                    if let (Some(database), Some(uploads), Some(destination)) =
                        (args.next(), args.next(), args.next())
                    {
                        mode = Mode::BackupWorkspace {
                            database: PathBuf::from(database),
                            uploads: PathBuf::from(uploads),
                            destination: PathBuf::from(destination),
                        };
                    }
                }
                "--verify-restic-backup" => {
                    mode = Mode::VerifyResticBackup;
                }
                "--restore-workspace" => {
                    if let (Some(bundle), Some(destination)) = (args.next(), args.next()) {
                        mode = Mode::RestoreWorkspace {
                            bundle: PathBuf::from(bundle),
                            destination: PathBuf::from(destination),
                        };
                    }
                }
                "--database" => {
                    if let Some(path) = args.next() {
                        database = Some(PathBuf::from(path));
                    }
                }
                "--server" => {
                    if let Some(url) = args.next() {
                        server = Some(url);
                    }
                }
                "--token" => {
                    if let Some(value) = args.next() {
                        token = Some(value);
                    }
                }
                _ => {}
            }
        }
        Self {
            mode,
            database,
            server,
            token,
            tray,
            login_start,
        }
    }
}
