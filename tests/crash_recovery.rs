//! Multi-process crash recovery (spec-368).

mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::store::{SqliteStore, WorkspaceStore};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn env_path(key: &str) -> Option<std::path::PathBuf> {
    std::env::var_os(key).map(std::path::PathBuf::from)
}

#[test]
fn crash_child_writer() {
    let Some(path) = env_path("ION_CRASH_CHILD_DB") else {
        return;
    };
    let ack_path = env_path("ION_CRASH_CHILD_ACK").expect("ack path");
    let store = SqliteStore::open(&path).expect("child open");
    let mut workspace = store
        .load()
        .expect("child load")
        .unwrap_or_else(|| Workspace::seed("crash-child"));
    let mut ack = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&ack_path)
        .expect("open ack");
    let mut iteration = 1u32;
    loop {
        workspace.pages[0].title = format!("committed-{iteration}");
        workspace.version = iteration as u64;
        store.persist(&workspace).expect("child persist");
        writeln!(ack, "{iteration}").expect("ack write");
        ack.flush().expect("ack flush");
        iteration += 1;
    }
}

#[test]
fn killed_writer_preserves_acknowledged_state_and_recovers_wal() {
    let dir = common::temp_dir("crash-recovery");
    let path = dir.join("crash.db");
    let ack_path = dir.join("acks.txt");
    {
        let store = SqliteStore::open(&path).expect("open");
        store
            .persist(&Workspace::seed("crash-parent"))
            .expect("seed persist");
    }
    let exe = std::env::current_exe().expect("current test exe");
    let mut child = Command::new(exe)
        .arg("--exact")
        .arg("crash_child_writer")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env("ION_CRASH_CHILD_DB", &path)
        .env("ION_CRASH_CHILD_ACK", &ack_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn child writer");

    let deadline = Instant::now() + Duration::from_secs(40);
    let mut acked = 0u32;
    while Instant::now() < deadline {
        if let Ok(text) = std::fs::read_to_string(&ack_path)
            && let Some(last) = text
                .lines()
                .filter_map(|line| line.trim().parse::<u32>().ok())
                .next_back()
        {
            acked = last;
            if acked >= 3 {
                break;
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            panic!("child exited before kill: {status:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(acked >= 3, "child did not acknowledge writes");
    child.kill().expect("kill child");
    let _ = child.wait();
    assert!(path.exists());

    // WAL/SHM files may remain; reopening must recover cleanly.
    let store = SqliteStore::open(&path).expect("reopen after crash");
    let raw = rusqlite::Connection::open(&path).expect("raw open");
    let integrity: String = raw
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity_check");
    assert_eq!(integrity, "ok");
    drop(raw);
    let loaded = store.load().expect("load after crash").expect("workspace");
    let title = &loaded.pages[0].title;
    let persisted = title
        .strip_prefix("committed-")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    assert!(
        persisted >= acked,
        "committed state {persisted} is behind acknowledged {acked} (title {title})"
    );
    assert!(loaded.version >= acked as u64);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn concurrent_process_writers_keep_snapshot_integrity() {
    let dir = common::temp_dir("crash-concurrent");
    let path = dir.join("shared.db");
    {
        let store = SqliteStore::open(&path).expect("open");
        store
            .persist(&Workspace::seed("crash-shared"))
            .expect("seed");
    }
    let exe = std::env::current_exe().expect("current test exe");
    let mut children = Vec::new();
    for index in 0..2 {
        let ack = dir.join(format!("child-{index}.ack"));
        let child = Command::new(&exe)
            .arg("--exact")
            .arg("crash_child_writer")
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env("ION_CRASH_CHILD_DB", &path)
            .env("ION_CRASH_CHILD_ACK", ack)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn concurrent writer");
        children.push(child);
    }
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut both_acked = false;
    while Instant::now() < deadline {
        both_acked = (0..2).all(|index| {
            std::fs::read_to_string(dir.join(format!("child-{index}.ack")))
                .map(|text| text.lines().count() >= 2)
                .unwrap_or(false)
        });
        if both_acked {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for child in &mut children {
        let _ = child.kill();
    }
    for child in &mut children {
        let _ = child.wait();
    }
    assert!(both_acked, "both processes should persist at least twice");
    let mut workspace = None;
    for _ in 0..20 {
        let store = SqliteStore::open(&path).expect("reopen shared db");
        if let Some(loaded) = store.load().expect("load")
            && !loaded.pages.is_empty()
        {
            workspace = Some(loaded);
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let workspace = workspace.expect("workspace pages survive concurrent writers");
    assert!(workspace.pages[0].title.starts_with("committed-"));
    let _ = std::fs::remove_dir_all(dir);
}
