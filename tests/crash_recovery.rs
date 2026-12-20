//! Multi-process SQLite crash recovery (specs 368 and 425).

mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::store::{SqliteStore, WorkspaceStore};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(40);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
const READY: &str = "phase workspace loaded";

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

#[test]
fn crash_child_writer() {
    let Some(path) = env_path("ION_CRASH_CHILD_DB") else {
        return;
    };
    let mut progress = std::io::stdout().lock();
    writeln!(progress, "\nphase spawned").expect("report child startup");
    progress.flush().expect("flush child startup");
    let store = SqliteStore::open(&path).expect("child open");
    writeln!(progress, "phase database opened").expect("report database open");
    progress.flush().expect("flush database phase");
    let mut workspace = store
        .load()
        .expect("child load")
        .expect("workspace seeded by parent");
    let gate = env_path("ION_CRASH_CHILD_GATE").expect("child start gate");
    let rounds: u64 = std::env::var("ION_CRASH_CHILD_ROUNDS")
        .expect("coordinated writer rounds")
        .parse()
        .expect("valid round count");
    let writer = std::env::var("ION_CRASH_CHILD_NAME").expect("child writer name");
    writeln!(progress, "{READY}").expect("report workspace load");
    progress.flush().expect("flush workspace phase");

    for iteration in 1u64.. {
        if iteration <= rounds + 1 {
            let round = gate.join(iteration.to_string());
            let deadline = Instant::now() + DEADLINE;
            while !round.is_file() {
                assert!(
                    Instant::now() < deadline,
                    "round {iteration} was never released"
                );
                std::thread::sleep(POLL_INTERVAL);
            }
        }
        workspace.pages[0].title = format!("committed-{writer}-{iteration}");
        workspace.version = iteration;
        store
            .persist(&workspace)
            .unwrap_or_else(|error| panic!("child {writer} commit {iteration}: {error}"));
        writeln!(progress, "committed {iteration}").expect("report commit");
        progress.flush().expect("flush commit acknowledgment");
    }
}

struct CrashWriter {
    name: String,
    child: Child,
    progress: PathBuf,
    errors: PathBuf,
}

impl CrashWriter {
    fn spawn(name: &str, path: &Path, gate: &Path, rounds: u64) -> Self {
        let dir = gate.parent().expect("start gate parent");
        let progress = dir.join(format!("{name}.log"));
        let errors = dir.join(format!("{name}.err"));
        let child = Command::new(std::env::current_exe().expect("current test exe"))
            .args([
                "--exact",
                "crash_child_writer",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("ION_CRASH_CHILD_DB", path)
            .env("ION_CRASH_CHILD_GATE", gate)
            .env("ION_CRASH_CHILD_ROUNDS", rounds.to_string())
            .env("ION_CRASH_CHILD_NAME", name)
            .stdout(Stdio::from(
                File::create(&progress).expect("create phase log"),
            ))
            .stderr(Stdio::from(
                File::create(&errors).expect("create error log"),
            ))
            .spawn()
            .unwrap_or_else(|error| panic!("spawn {name}: {error}"));
        Self {
            name: name.into(),
            child,
            progress,
            errors,
        }
    }

    fn progress(&self) -> String {
        fs::read_to_string(&self.progress).expect("read child phase log")
    }

    fn diagnostics(&self) -> String {
        let progress = self.progress();
        let last_phase = progress
            .lines()
            .rev()
            .find(|line| line.starts_with("phase ") || line.starts_with("committed "))
            .unwrap_or("no phase reported");
        let errors = fs::read_to_string(&self.errors).expect("read child error log");
        format!("{} ({last_phase}): {errors}", self.name)
    }

    fn interrupt(&mut self) {
        self.child.kill().expect("interrupt writer");
    }

    fn reap(&mut self) {
        self.child.wait().expect("reap interrupted writer");
    }
}

impl Drop for CrashWriter {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn wait_for_writers(
    writers: &mut [CrashWriter],
    phase: &str,
    reached: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + DEADLINE;
    loop {
        let mut all_reached = true;
        for writer in &mut *writers {
            if let Some(status) = writer.child.try_wait().expect("poll child status") {
                return Err(format!(
                    "writer exited with {status} before {phase}: {}",
                    writer.diagnostics()
                ));
            }
            all_reached &= reached(&writer.progress());
        }
        if all_reached {
            return Ok(());
        }
        if Instant::now() >= deadline {
            let diagnostics: Vec<_> = writers.iter().map(CrashWriter::diagnostics).collect();
            return Err(format!(
                "timed out waiting for {phase}: {}",
                diagnostics.join("\n")
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn last_acknowledged(progress: &str) -> u64 {
    progress
        .rsplit_once('\n')
        .into_iter()
        .flat_map(|(complete, _)| complete.lines().rev())
        .find_map(|line| line.strip_prefix("committed ")?.parse().ok())
        .unwrap_or_default()
}

fn acknowledge_then_interrupt(path: &Path, gate: &Path, names: &[&str], rounds: u64) -> Vec<u64> {
    fs::create_dir(gate).expect("create write gate directory");
    let mut writers: Vec<_> = names
        .iter()
        .map(|name| CrashWriter::spawn(name, path, gate, rounds))
        .collect();
    wait_for_writers(&mut writers, READY, |progress| {
        progress.lines().any(|line| line == READY)
    })
    .unwrap_or_else(|error| panic!("{error}"));
    for round in 1..=rounds {
        File::create(gate.join(round.to_string())).expect("release write round");
        wait_for_writers(&mut writers, &format!("commit {round}"), |progress| {
            last_acknowledged(progress) >= round
        })
        .unwrap_or_else(|error| panic!("{error}"));
    }
    File::create(gate.join((rounds + 1).to_string())).expect("release writers for interruption");
    for writer in &mut writers {
        writer.interrupt();
    }
    for writer in &mut writers {
        writer.reap();
    }
    writers
        .iter()
        .map(|writer| last_acknowledged(&writer.progress()))
        .collect()
}

fn recover(path: &Path) -> Workspace {
    let store = SqliteStore::open(path).expect("reopen after crash");
    let raw = rusqlite::Connection::open(path).expect("raw open");
    let integrity: String = raw
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity_check");
    assert_eq!(integrity, "ok");
    store.load().expect("load after crash").expect("workspace")
}

fn committed_version(workspace: &Workspace) -> (&str, u64) {
    let (writer, version) = workspace.pages[0]
        .title
        .strip_prefix("committed-")
        .and_then(|title| title.rsplit_once('-'))
        .expect("title written by a child");
    let version = version.parse().expect("version in title");
    assert_eq!(
        workspace.version, version,
        "snapshot revision and title agree"
    );
    (writer, version)
}

#[test]
fn child_reports_last_phase_when_database_open_fails() {
    let dir = common::temp_dir("crash-invalid-database");
    let mut writers = [CrashWriter::spawn("invalid", &dir, &dir.join("start"), 1)];
    let diagnostics = wait_for_writers(&mut writers, READY, |progress| progress.contains(READY))
        .expect_err("invalid database path should stop the child");
    drop(writers);
    fs::remove_dir_all(dir).expect("remove test directory");
    assert!(diagnostics.contains("writer exited with"), "{diagnostics}");
    assert!(diagnostics.contains("phase spawned"), "{diagnostics}");
    assert!(diagnostics.contains("child open"), "{diagnostics}");
}

#[test]
fn killed_writer_preserves_acknowledged_state_and_recovers_wal() {
    let dir = common::temp_dir("crash-recovery");
    let path = dir.join("crash.db");
    SqliteStore::open(&path)
        .expect("open")
        .persist(&Workspace::seed("crash-parent"))
        .expect("seed persist");

    let acknowledgments = acknowledge_then_interrupt(&path, &dir.join("start"), &["solo"], 3);
    let acked = acknowledgments[0];
    let workspace = recover(&path);
    let (writer, version) = committed_version(&workspace);
    assert_eq!(writer, "solo");
    assert!(
        version >= acked,
        "committed {version}, acknowledged {acked}"
    );
    fs::remove_dir_all(dir).expect("remove test directory");
}

#[test]
fn concurrent_process_writers_keep_snapshot_integrity() {
    let dir = common::temp_dir("crash-concurrent");
    let path = dir.join("shared.db");
    let original = Workspace::seed("crash-shared");
    SqliteStore::open(&path)
        .expect("open")
        .persist(&original)
        .expect("seed");

    let names = ["first", "second"];
    let acknowledgments = acknowledge_then_interrupt(&path, &dir.join("start"), &names, 2);
    let workspace = recover(&path);
    let (writer, version) = committed_version(&workspace);
    let winner = names
        .iter()
        .position(|name| *name == writer)
        .expect("known writer");
    let acked = acknowledgments[winner];
    assert!(
        version >= acked,
        "{writer}: committed {version}, acknowledged {acked}"
    );
    assert_eq!(workspace.settings.id, original.settings.id);
    fs::remove_dir_all(dir).expect("remove test directory");
}
