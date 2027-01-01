//! Portable documentation gate (spec-128).
//!
//! Runs without PowerShell: `cargo test --test docs` checks relative Markdown
//! links, table column counts and Mermaid fence/type validity. The PowerShell
//! scripts remain as a fast pre-check, but this test is the cross-platform
//! source of truth.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn markdown_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if matches!(
            name.as_ref(),
            "target" | ".git" | "node_modules" | ".cargo" | "dist"
        ) {
            continue;
        }
        if path.is_dir() {
            markdown_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }
}

fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn links(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(index) = rest.find("](") {
        let after = &rest[index + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        found.push(&after[..end]);
        rest = &after[end + 1..];
    }
    found
}

fn pipe_count(line: &str) -> usize {
    line.replace("\\|", "").matches('|').count()
}

fn is_table_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.ends_with('|')
}

fn allowed_mermaid(first: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "flowchart",
        "graph",
        "sequenceDiagram",
        "classDiagram",
        "erDiagram",
        "stateDiagram",
        "gantt",
        "pie",
        "journey",
        "gitGraph",
        "mindmap",
        "timeline",
        "quadrantChart",
        "requirementDiagram",
        "C4Context",
    ];
    PREFIXES.iter().any(|prefix| first.starts_with(prefix))
}

#[test]
fn documentation_links_tables_and_mermaid_are_consistent() {
    let mut files = Vec::new();
    markdown_files(&root(), &mut files);
    files.sort();
    assert!(!files.is_empty(), "no Markdown files found");

    let mut issues = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            issues.push(format!("{}: unreadable", relative(&path)));
            continue;
        };
        let mut in_table = false;
        let mut expected = 0usize;
        let mut in_mermaid = false;
        let mut mermaid_start = 0usize;
        let mut mermaid_first = String::new();

        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;

            for target in links(line) {
                let target = target.trim();
                if target.starts_with("http:")
                    || target.starts_with("https:")
                    || target.starts_with("mailto:")
                    || target.starts_with('#')
                {
                    continue;
                }
                let target = target.split('#').next().unwrap_or("").trim();
                if target.is_empty() {
                    continue;
                }
                let resolved = path.parent().unwrap_or(Path::new(".")).join(target);
                if !resolved.exists() {
                    issues.push(format!(
                        "link: {}:{} -> {}",
                        relative(&path),
                        line_number,
                        target
                    ));
                }
            }

            if line.trim_start().starts_with("```mermaid") {
                in_mermaid = true;
                mermaid_start = line_number;
                mermaid_first.clear();
                continue;
            }
            if in_mermaid && line.trim() == "```" {
                if !allowed_mermaid(&mermaid_first) {
                    issues.push(format!(
                        "mermaid: {}:{}: unrecognized type '{}'",
                        relative(&path),
                        mermaid_start,
                        mermaid_first
                    ));
                }
                in_mermaid = false;
                continue;
            }
            if in_mermaid && mermaid_first.is_empty() && !line.trim().is_empty() {
                mermaid_first = line.trim().to_string();
            }

            if is_table_line(line) {
                let pipes = pipe_count(line);
                if !in_table {
                    in_table = true;
                    expected = pipes;
                } else if pipes != expected {
                    issues.push(format!(
                        "table: {}:{}: {} pipes, expected {}",
                        relative(&path),
                        line_number,
                        pipes,
                        expected
                    ));
                }
            } else {
                in_table = false;
            }
        }

        if in_mermaid {
            issues.push(format!(
                "mermaid: {}: unclosed fence at line {}",
                relative(&path),
                mermaid_start
            ));
        }
    }

    assert!(
        issues.is_empty(),
        "documentation issues:\n{}",
        issues.join("\n")
    );
}

#[test]
fn technical_study_guide_covers_learning_levels_questions_and_experiments() {
    let guide = fs::read_to_string(root().join("docs/technical-study-guide.md")).unwrap();
    for required in [
        "Five levels of learning",
        "Reconhecer",
        "Explicar",
        "Aplicar",
        "Diagnosticar",
        "Projetar",
        "Self-assessment: eighteen study questions",
        "Why Ports and Adapters?",
        "When to use `Arc`, `Mutex` and `RwLock`?",
        "What problem does a CRDT solve?",
        "What is the difference between a lease and a fencing token?",
        "How do you avoid split-brain?",
        "Why can copying an open SQLite file be insufficient?",
        "Why use Argon2id instead of SHA-256 for passwords?",
        "How do you protect webhooks against SSRF?",
        "A learning laboratory: independent experiments",
        "Implement a CRDT counter",
        "Writing and teaching topics",
        "Reproducing the large-workspace benchmark case study",
        "3,134.60 ms",
        "426.93 ms",
        "Dogfooding and incident records",
        "Twelve-week study plan",
        "How to use this guide while studying",
        "default local profile is SQLite",
        "fresh profile is seeded directly in SQLite",
        "End-to-end encrypted vault",
        "ion-model",
        "spec-0598-remove-legacy-desktop-json-migration.md",
    ] {
        assert!(
            guide.contains(required),
            "technical study guide is missing {required}"
        );
    }
    for forbidden in [
        "interview",
        "Interview",
        "Job targets",
        "job target",
        "portfolio",
        "Portfolio",
        "pre-sqlite.bak",
        "Suggested eight-week study plan",
    ] {
        assert!(
            !guide.contains(forbidden),
            "technical study guide should not contain {forbidden}"
        );
    }
}

#[test]
fn dogfooding_guide_covers_single_node_backup_restore_export_and_triage() {
    let guide = fs::read_to_string(root().join("docs/operations/dogfooding.md")).unwrap();
    for required in [
        "single-node",
        "ION_OF_NOTES_IMAGE",
        "--backup-workspace",
        "--restore-workspace",
        "fresh",
        "upload",
        "export",
        "disposable",
        "Projeto Conlang",
        "Week 1",
        "Week 2",
        "Week 3",
        "Week 4",
        "triage",
    ] {
        assert!(
            guide.to_lowercase().contains(&required.to_lowercase()),
            "dogfooding runbook is missing {required}"
        );
    }
    let deployment = fs::read_to_string(root().join("docs/operations/deployment.md")).unwrap();
    assert!(deployment.contains("--backup-workspace"));
    assert!(deployment.contains("--restore-workspace"));
    let index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(index.contains("dogfooding.md"));
}

#[test]
fn multi_node_operations_guide_covers_prerequisites_and_recovery() {
    let guide = fs::read_to_string(root().join("docs/operations/multi-node.md")).unwrap();
    let guide_lower = guide.to_lowercase();
    for required in [
        "local-desktop",
        "single-node-self-hosted",
        "multi-node-self-hosted",
        "ION_OF_NOTES_NODE_ID",
        "PostgreSQL",
        "shared content",
        "RevisionCoordinator",
        "ContentStore",
        "ClusterEventBus",
        "WorkerCoordinator",
        "stale node",
        "reset_required",
        "quiesce",
        "second backup",
        "Runtime verified",
        "Operationally verified",
    ] {
        assert!(
            guide_lower.contains(&required.to_lowercase()),
            "multi-node operations guide is missing {required}"
        );
    }
    assert!(guide.contains("| Runtime verified | Complete |"));
    assert!(guide.contains("| Operationally verified | Complete |"));
    assert!(guide.contains("scripts/powershell/smoke-multi-node.ps1"));
    assert!(guide.contains("scripts/powershell/smoke-rolling-migration.ps1"));
    assert!(guide.contains("cross-version"));
    assert!(
        !guide.contains("cross-version N→N+1 migration rehearsal is still future work"),
        "cross-version rolling rehearsal must replace the old pending limitation"
    );
    let deployment = fs::read_to_string(root().join("docs/operations/deployment.md")).unwrap();
    assert!(deployment.contains("multi-node.md"));
    let index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(index.contains("multi-node.md"));
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    assert!(review.contains("adr-023-multi-node-consistency.md"));
    for (index, number) in [
        (1, 475),
        (2, 476),
        (3, 477),
        (4, 478),
        (5, 478),
        (6, 483),
        (7, 480),
        (8, 479),
        (9, 482),
        (10, 481),
    ] {
        let id = format!("R13-{index:02}");
        let line = review
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        let spec = format!("../spec/spec-{number:04}-");
        assert!(line.contains(&spec), "{id} must link spec {number}: {line}");
    }
    for (index, number) in [
        (1, 485),
        (2, 486),
        (3, 487),
        (4, 488),
        (5, 489),
        (6, 490),
        (7, 491),
        (8, 492),
        (9, 493),
        (10, 494),
        (11, 496),
        (12, 497),
    ] {
        let id = format!("R14-{index:02}");
        let line = review
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        let spec = format!("../spec/spec-{number:04}-");
        assert!(line.contains(&spec), "{id} must link spec {number}: {line}");
        for number in [
            485, 486, 487, 488, 489, 490, 491, 492, 493, 494, 495, 496, 497, 498,
        ] {
            let file = fs::read_dir(root().join("spec"))
                .unwrap()
                .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().to_string()))
                .find(|name| name.starts_with(&format!("spec-{number:04}-")))
                .unwrap_or_else(|| panic!("missing spec {number}"));
            assert!(file.ends_with(".md"));
        }
    }
    assert_eq!(
        review
            .lines()
            .filter(|line| line.trim_start().starts_with("| R14-"))
            .count(),
        12,
        "expected 12 distinct R14 ledger rows"
    );
    assert!(deployment.contains("ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS"));
    let testing = fs::read_to_string(root().join("docs/testing.md")).unwrap();
    assert!(testing.contains("tests/postgres_perf.rs"));
    assert!(testing.contains("explicit clock") || testing.contains("explicit clocks"));
    let guide = fs::read_to_string(root().join("docs/operations/multi-node.md")).unwrap();
    assert!(guide.contains("schema 6→14"));
    assert!(guide.contains("target/review16-77547382/summary.json"));
    assert!(guide.contains("blocked-write-during-replacement"));
    assert!(guide.contains("legacy-pending-publication-recovery"));
}

#[test]
fn sixteenth_review_ledger_and_spec_index_are_complete() {
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(review.contains("### Sixteenth comprehensive review (R16-01 through R16-05)"));
    for number in 1..=5 {
        let id = format!("R16-{number:02}");
        let line = review
            .lines()
            .find(|line| line.starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        assert!(
            line.contains("../spec/spec-"),
            "{id} must link an implementation spec: {line}"
        );
        assert!(
            review.contains(&format!("| {id} ")),
            "current open findings must include {id}"
        );
    }
    for spec in 524..=538 {
        let name = format!("spec-{spec:04}-");
        assert!(
            fs::read_dir(root().join("spec"))
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| entry.file_name().to_string_lossy().starts_with(&name)),
            "missing sixteenth-review spec {spec}"
        );
        assert!(
            spec_index.contains(&format!("[{spec:04}]")),
            "spec index is missing spec {spec}"
        );
    }
    assert!(docs_index.contains("`spec-0001` .. `spec-"));
    assert!(spec_index.contains("Specs 420-"));
    assert!(docs_index.contains("schema 6→14"));
    assert!(docs_index.contains("target/review16-77547382/summary.json"));
}

#[test]
fn seventeenth_review_ledger_and_spec_index_are_complete() {
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(review.contains("### Seventeenth comprehensive review (R17-01 through R17-06)"));
    assert!(review.contains("| 17 | At `eb00b07` | R17-01 through R17-06"));
    for number in 1..=6 {
        let id = format!("R17-{number:02}");
        let line = review
            .lines()
            .find(|line| line.starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        assert!(
            line.contains("../spec/spec-"),
            "{id} must link an implementation spec: {line}"
        );
        assert!(
            review.contains(&format!("| {id} ")),
            "current open findings must include {id}"
        );
    }
    for spec in 539..=554 {
        let name = format!("spec-{spec:04}-");
        assert!(
            fs::read_dir(root().join("spec"))
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| entry.file_name().to_string_lossy().starts_with(&name)),
            "missing seventeenth-review spec {spec}"
        );
        assert!(
            spec_index.contains(&format!("[{spec:04}]")),
            "spec index is missing spec {spec}"
        );
    }
    assert!(docs_index.contains("`spec-0001` .. `spec-"));
    assert!(spec_index.contains("Specs 420-"));
    assert!(docs_index.contains("schema v16"));
    assert!(review.contains("schema v15"));
    assert!(review.contains("schema v16"));
    assert!(review.contains("spec-0551-"));
    assert!(docs_index.contains("seventeenth-review"));
    let study = fs::read_to_string(root().join("docs/technical-study-guide.md")).unwrap();
    assert!(study.contains(
        "Seventeenth-review lessons: compensation identity, bounded cleanup and maintenance budgets"
    ));
    let testing = fs::read_to_string(root().join("docs/testing.md")).unwrap();
    assert!(testing.contains("`tests/multi_node_postgres/` | opt-in (53)"));
    assert!(testing.contains("worker_lock"));
    let multi_node = fs::read_to_string(root().join("docs/operations/multi-node.md")).unwrap();
    assert!(multi_node.contains("current v6→v16"));
    assert!(multi_node.contains("last recorded Docker rehearsal v6→v16"));
    assert!(multi_node.contains("`tests/multi_node_postgres/`"));
    let data_model = fs::read_to_string(root().join("docs/data-model.md")).unwrap();
    assert!(data_model.contains("renewal_revision"));
    let architecture = fs::read_to_string(root().join("docs/architecture.md")).unwrap();
    assert!(architecture.contains("schema v16"));
}

#[test]
fn residual_closure_and_schema_16_reconciliation_are_complete() {
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    let study = fs::read_to_string(root().join("docs/technical-study-guide.md")).unwrap();
    let testing = fs::read_to_string(root().join("docs/testing.md")).unwrap();
    let multi_node = fs::read_to_string(root().join("docs/operations/multi-node.md")).unwrap();
    let deployment = fs::read_to_string(root().join("docs/operations/deployment.md")).unwrap();
    let data_model = fs::read_to_string(root().join("docs/data-model.md")).unwrap();
    let requirements = fs::read_to_string(root().join("docs/requirements.md")).unwrap();
    for number in 555..=558 {
        let name = format!("spec-{number:04}-");
        assert!(
            fs::read_dir(root().join("spec"))
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| entry.file_name().to_string_lossy().starts_with(&name)),
            "missing residual-closure spec {number}"
        );
        assert!(
            spec_index.contains(&format!("[{number:04}]")),
            "spec index is missing spec {number}"
        );
    }
    assert!(docs_index.contains("`spec-0001` .. `spec-"));
    assert!(spec_index.contains("Specs 420-"));
    assert!(review.contains("| R17 residual closure"));
    assert!(review.contains("target/rolling-migration/summary.json"));
    assert!(review.contains("`850af42`"));
    assert!(review.contains("schema 6→16"));
    assert!(docs_index.contains("schema 6→16"));
    assert!(docs_index.contains("target/rolling-migration/summary.json"));
    assert!(docs_index.contains("`850af42`"));
    assert!(multi_node.contains("schema 6→16"));
    assert!(multi_node.contains("target/rolling-migration/summary.json"));
    assert!(multi_node.contains("`850af42`"));
    assert!(deployment.contains("schema 6→16"));
    assert!(deployment.contains("current schema v16"));
    assert!(testing.contains("opt-in (53)"));
    assert!(testing.contains("schema 6→16"));
    assert!(data_model.contains("cluster_deferred_ownership_cleanups"));
    assert!(requirements.contains("schema 6→16"));
    assert!(study.contains(
        "Closing residuals: lock-free coordination, durable compensation and scheduled maintenance"
    ));
    assert!(study.contains("cluster_deferred_ownership_cleanups"));
    assert!(study.contains("ClusterMaintenance"));
    let agents = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    assert!(agents.contains("ordered schema migrations (v16)"));
    assert!(agents.contains("schema 6→16"));
    assert!(agents.contains("target/rolling-migration/summary.json"));
}

#[test]
fn performance_and_fallback_closure_are_documented() {
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    let testing = fs::read_to_string(root().join("docs/testing.md")).unwrap();
    let roadmap =
        fs::read_to_string(root().join("docs/engineering/performance-roadmap.md")).unwrap();
    let study = fs::read_to_string(root().join("docs/technical-study-guide.md")).unwrap();
    for number in 559..=563 {
        let name = format!("spec-{number:04}-");
        assert!(
            fs::read_dir(root().join("spec"))
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| entry.file_name().to_string_lossy().starts_with(&name)),
            "missing performance residual spec {number}"
        );
        assert!(
            spec_index.contains(&format!("[{number:04}]")),
            "spec index is missing spec {number}"
        );
    }
    assert!(review.contains("R15/R16 live performance residuals"));
    assert!(review.contains("cluster-harness page-marker deltas"));
    assert!(review.contains("checkpoint generation/reset protocol"));
    assert!(review.contains("stale-client offline text rebasing"));
    assert!(review.contains("External custom adapters"));
    assert!(docs_index.contains("page-marker deltas"));
    assert!(docs_index.contains("baseline-aware"));
    assert!(docs_index.contains("CRDT checkpoint generations"));
    assert!(docs_index.contains("offline stale-client edit rebasing"));
    assert!(testing.contains("opt-in (53)"));
    assert!(testing.contains("page-marker projection deltas"));
    assert!(testing.contains("SQLite page-marker projection deltas"));
    assert!(testing.contains("checkpoint reset offline edit rebasing"));
    assert!(roadmap.contains("After page-marker deltas (spec 559)"));
    assert!(roadmap.contains("peer-invalidated reads used 20 page deltas"));
    assert!(roadmap.contains("zero full snapshot loads"));
    assert!(roadmap.contains("baseline-aware"));
    assert!(roadmap.contains("in-place"));
    assert!(roadmap.contains("deterministic compact checkpoints"));
    assert!(study.contains(
        "Closing the live performance residuals: page deltas, baseline COPY reuse and in-place CRDT updates"
    ));
    assert!(study.contains("checkpoint reset protocol"));
    assert!(study.contains("CrdtSession::rebase_after_reset"));
}

#[test]
fn gate_scripts_retain_failed_diagnostics_and_check_committed_whitespace() {
    let check_tests =
        fs::read_to_string(root().join("scripts/powershell/check-tests.ps1")).unwrap();
    assert!(check_tests.contains("target/gate-logs"));
    assert!(check_tests.contains("Set-Content"));
    assert!(check_tests.contains("failed with exit code"));
    assert!(check_tests.contains("ErrorActionPreference = \"Continue\""));
    let whitespace =
        fs::read_to_string(root().join("scripts/powershell/check-whitespace.ps1")).unwrap();
    assert!(whitespace.contains("git diff --check"));
    assert!(whitespace.contains("ION_OF_NOTES_WHITESPACE_BASE"));
    assert!(whitespace.contains("merge-base"));
    let quality_ps = fs::read_to_string(root().join("scripts/powershell/quality.ps1")).unwrap();
    assert!(quality_ps.contains("check-whitespace.ps1"));
    let quality_sh = fs::read_to_string(root().join("scripts/bash/quality.sh")).unwrap();
    assert!(quality_sh.contains("git diff --check"));
    let ci = fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    assert!(ci.contains("check-whitespace.ps1"));
    let testing = fs::read_to_string(root().join("docs/testing.md")).unwrap();
    assert!(testing.contains("target/gate-logs"));
    assert!(testing.contains("check-whitespace.ps1"));
}

#[test]
fn scripts_are_grouped_by_language_with_bilingual_counterparts() {
    let root_dir = root().join("scripts");
    let mut powershell = std::collections::BTreeSet::new();
    for entry in fs::read_dir(root_dir.join("powershell")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(stem) = name.strip_suffix(".ps1") {
            powershell.insert(stem.to_string());
        }
    }
    let mut bash = std::collections::BTreeSet::new();
    for entry in fs::read_dir(root_dir.join("bash")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(stem) = name.strip_suffix(".sh") {
            bash.insert(stem.to_string());
        }
    }
    assert_eq!(
        powershell, bash,
        "every PowerShell script needs a bash counterpart and vice versa"
    );
    for required in [
        "check-docs",
        "check-links",
        "check-mermaid",
        "check-tables",
        "check-tests",
        "check-whitespace",
        "quality",
        "smoke-server",
        "smoke-docker",
        "smoke-backup-restore",
        "smoke-external",
        "smoke-multi-node",
        "smoke-rolling-migration",
        "backup-postgres",
        "restore-postgres",
        "backup-restic",
        "backup-restic-maintenance",
        "smoke-retention",
        "smoke-recovery",
        "smoke-images",
        "android-spike",
        "build-android",
        "smoke-android",
        "smoke-android-physical",
        "smoke-android-node",
        "package-linux",
        "package-android",
        "package-windows",
    ] {
        assert!(
            powershell.contains(required),
            "missing script pair {required}"
        );
    }
    assert_eq!(
        fs::read_dir(&root_dir)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().to_string();
                (name.ends_with(".ps1") || name.ends_with(".sh")).then_some(name)
            })
            .count(),
        0,
        "scripts must live under scripts/powershell or scripts/bash"
    );
    let bash_android = fs::read_to_string(root_dir.join("bash/build-android.sh")).unwrap();
    assert!(bash_android.contains("aapt2") && bash_android.contains("apksigner"));
    let bash_smoke = fs::read_to_string(root_dir.join("bash/smoke-server.sh")).unwrap();
    assert!(bash_smoke.contains("/health") && bash_smoke.contains("/api/v2/auth/login"));
    let android_node = fs::read_to_string(root_dir.join("smoke_android_node.py")).unwrap();
    for required in [
        "adb reverse",
        "ION_OF_NOTES_NODE_ID=node-android",
        "cluster_content_objects",
        "android-offline-linux-serves",
        "linux-offline-android-serves",
        "redis-shared-quota",
        "LINUX + ANDROID MULTI-NODE SMOKE PASSED",
        "summary.json",
        "assert_logs_have_no_panics",
        "panic detected in preserved node log",
        "linux_runs",
        "android_runs",
    ] {
        assert!(
            android_node.contains(required),
            "android-node rehearsal missing {required}"
        );
    }
    let multi_node = fs::read_to_string(root().join("docs/operations/multi-node.md")).unwrap();
    assert!(multi_node.contains("smoke-android-node.sh") && multi_node.contains("SM-X230"));
    assert!(
        fs::read_to_string(root().join("docs/testing.md"))
            .unwrap()
            .contains("smoke-android-node.sh")
    );
    let ps_backup = fs::read_to_string(root_dir.join("powershell/backup-postgres.ps1")).unwrap();
    assert!(ps_backup.contains("COMMITTED") && ps_backup.contains("manifest.json"));
    for pair in ["package-linux", "package-android", "package-windows"] {
        for dir in ["bash", "powershell"] {
            let ext = if dir == "bash" { "sh" } else { "ps1" };
            let text =
                fs::read_to_string(root_dir.join(dir).join(format!("{pair}.{ext}"))).unwrap();
            assert!(
                text.contains("manifest.json") && text.contains("SHA256SUMS"),
                "{pair}.{ext} must emit manifest and checksums"
            );
            assert!(
                text.contains("ion-of-notes-server"),
                "{pair}.{ext} must include server artifact"
            );
            assert!(
                text.contains("ion-of-notes"),
                "{pair}.{ext} must include client artifact"
            );
            if pair == "package-windows" {
                assert!(
                    text.contains("/usr/local/cargo/bin"),
                    "package-windows.{ext} must keep the container Rust PATH"
                );
                assert!(
                    text.contains("ion-of-notes-*.zip") || text.contains("/out/*"),
                    "package-windows.{ext} must copy/clean the Docker archive output"
                );
            }
        }
    }
    let packaging = fs::read_to_string(root().join("docs/operations/packaging.md")).unwrap();
    assert!(
        packaging.contains("package-linux")
            && packaging.contains("package-android")
            && packaging.contains("package-windows")
    );
    let readme = fs::read_to_string(root_dir.join("README.md")).unwrap();
    assert!(readme.contains("scripts/powershell/quality.ps1"));
    assert!(readme.contains("scripts/bash/quality.sh"));
    assert!(readme.contains("spec 0672"));
    let quality_bash = fs::read_to_string(root_dir.join("bash/quality.sh")).unwrap();
    assert!(quality_bash.contains("check-tests.sh") && quality_bash.contains("check-docs.sh"));
}

#[test]
fn committed_changes_have_no_whitespace_errors() {
    if std::env::var_os("ION_OF_NOTES_SKIP_COMMITTED_WHITESPACE").is_some() {
        return;
    }
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(root())
            .output()
    };
    let Ok(base) = git(&["merge-base", "HEAD", "origin/main"]) else {
        return;
    };
    if !base.status.success() {
        return;
    }
    let base = String::from_utf8_lossy(&base.stdout).trim().to_string();
    if base.is_empty() {
        return;
    }
    let check = git(&["diff", "--check", &base]).expect("git diff --check");
    assert!(
        check.status.success(),
        "committed range has whitespace errors:\n{}{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn agents_module_tree_matches_the_source_filesystem() {
    let agents = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    let agents = agents.replace("\r\n", "\n");
    let block = agents
        .split_once("## Architecture\n\n```\n")
        .and_then(|(_, rest)| rest.split_once("\n```\n\nDependency direction:"))
        .map(|(block, _)| block)
        .expect("AGENTS architecture tree");
    let mut inside_src = false;
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut listed = std::collections::BTreeSet::new();
    for line in block.lines() {
        if !inside_src {
            if line.trim_end() == "src/" {
                inside_src = true;
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            break;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        let token = line.split_whitespace().next().unwrap_or("");
        while stack.last().is_some_and(|(level, _)| *level >= indent) {
            stack.pop();
        }
        let is_dir = token.ends_with('/');
        let name = token.trim_end_matches('/');
        let prefix = stack
            .iter()
            .map(|(_, part)| part.as_str())
            .collect::<Vec<_>>()
            .join("/");
        let relative = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        if is_dir {
            stack.push((indent, name.to_string()));
        } else {
            assert!(
                root().join("src").join(&relative).is_file(),
                "AGENTS.md lists missing module src/{relative}"
            );
            listed.insert(relative);
        }
    }
    let mut actual = std::collections::BTreeSet::new();
    fn walk(dir: &Path, base: &Path, out: &mut std::collections::BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.insert(
                    path.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    walk(&root().join("src"), &root().join("src"), &mut actual);
    let missing: Vec<_> = actual.difference(&listed).cloned().collect();
    assert!(
        missing.is_empty(),
        "AGENTS.md architecture tree omits source modules: {missing:?}"
    );
    for required in [
        "cluster/mod.rs",
        "ops/workspace_bundle.rs",
        "credential_store.rs",
        "media.rs",
        "app/platform.rs",
        "app/media_staging.rs",
        "ui/media_operation.rs",
        "server/handlers/media.rs",
    ] {
        assert!(listed.contains(required), "AGENTS tree missing {required}");
    }
}

#[test]
fn documentation_index_and_work_status_are_consistent_with_files() {
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    let max_adr = fs::read_dir(root().join("docs/adr"))
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            name.strip_prefix("adr-")
                .and_then(|rest| rest.split('-').next())
                .and_then(|number| number.parse::<u32>().ok())
        })
        .max()
        .expect("at least one ADR");
    assert!(
        docs_index.contains(&format!("docs/adr/adr-001..{max_adr:03}")),
        "docs/index.md ADR range is stale (max ADR {max_adr:03})"
    );
    assert!(
        !docs_index.contains("seventh-review plan currently"),
        "docs/index.md still describes the seventh-review specs as an unimplemented plan"
    );
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    for contradiction in [
        "multi-node fan-out remains out of scope",
        "| Multi-node fan-out | roadmap | **Deferred:**",
        "**Runtime verified** pending emulator/device smoke",
    ] {
        assert!(
            !spec_index.contains(contradiction),
            "spec/README.md retains contradictory status: {contradiction}"
        );
    }
    assert!(spec_index.contains("Production auth / WebSocket / PostgreSQL / multi-node"));
    assert!(spec_index.contains("401-418"));
}

#[test]
fn eighth_and_ninth_review_ledgers_match_implemented_specs() {
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    let spec_index = fs::read_to_string(root().join("spec/README.md")).unwrap();
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    let mut statuses = std::collections::BTreeMap::<u32, String>::new();
    for line in spec_index
        .lines()
        .filter(|line| line.trim_start().starts_with("| ["))
    {
        let cells: Vec<&str> = line.split('|').collect();
        if cells.len() < 5 {
            continue;
        }
        let Some((_, after)) = cells[1].split_once('[') else {
            continue;
        };
        let Some((number, _)) = after.split_once(']') else {
            continue;
        };
        let Ok(number) = number.parse::<u32>() else {
            continue;
        };
        let status = cells[3]
            .trim()
            .trim_matches('*')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        statuses.insert(number, status);
    }
    let latest = *statuses.keys().max().expect("indexed specs");
    assert!(
        latest >= 443,
        "latest indexed spec should cover the ninth review, got {latest}"
    );
    for number in 437..=latest {
        assert_eq!(
            statuses.get(&number).map(String::as_str),
            Some("implemented"),
            "spec {number} must be implemented through the current latest spec"
        );
    }
    assert!(
        docs_index.contains(&format!("`spec-0001` .. `spec-{latest:04}`")),
        "docs/index.md latest spec range is stale"
    );
    assert!(
        spec_index.contains(&format!("Specs 420-{latest:03}")),
        "spec/README.md work status range is stale"
    );

    for (round, count) in [(8, 13), (12, 11)] {
        for number in 1..=count {
            let prefix = format!("| R{round}-{number:02} |");
            assert_eq!(
                review
                    .lines()
                    .filter(|line| line.starts_with(&prefix))
                    .count(),
                1,
                "expected one ledger row for {prefix}"
            );
        }
    }
    for number in 1..=7 {
        assert!(
            review.contains(&format!("| R9-{number:02} |")),
            "review-response.md is missing R9-{number:02}"
        );
    }
    let mut ledger_specs = std::collections::BTreeMap::<String, Vec<u32>>::new();
    for line in review.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("| R8-") && !trimmed.starts_with("| R9-") {
            continue;
        }
        let cells: Vec<&str> = trimmed.split('|').collect();
        let id = cells
            .get(1)
            .map(|cell| cell.trim().to_string())
            .unwrap_or_default();
        let mut numbers = Vec::new();
        let mut rest = trimmed;
        while let Some((_, after)) = rest.split_once("../spec/spec-") {
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(number) = digits.parse::<u32>() {
                numbers.push(number);
            }
            rest = after;
        }
        assert!(
            !numbers.is_empty(),
            "{id} must link at least one specification"
        );
        for number in &numbers {
            assert_eq!(
                statuses.get(number).map(String::as_str),
                Some("implemented"),
                "{id} references spec {number}, which is not indexed as implemented"
            );
        }
        ledger_specs.insert(id, numbers);
    }
    assert_eq!(
        ledger_specs.len(),
        20,
        "expected 13 R8 and 7 R9 ledger rows"
    );
    assert!(
        ledger_specs
            .get("R9-07")
            .is_some_and(|numbers| numbers.contains(&443)),
        "R9-07 must reference spec 443"
    );
    let mut r8_rows = 0;
    let mut r12_rows = 0;
    for line in review.lines().map(str::trim) {
        if line.starts_with("| R8-") {
            r8_rows += 1;
            let cells: Vec<&str> = line.split('|').collect();
            assert!(cells.len() >= 8, "R8 ledger rows need six columns: {line}");
            assert!(!cells[3].trim().is_empty(), "R8 status is empty: {line}");
            assert!(
                cells[4].contains("../spec/"),
                "R8 row must keep specification links in the Spec column: {line}"
            );
        } else if line.starts_with("| R12-") {
            r12_rows += 1;
            let cells: Vec<&str> = line.split('|').collect();
            assert!(
                cells.len() >= 7,
                "R12 ledger rows need five columns: {line}"
            );
            assert!(
                cells[4].contains("../spec/"),
                "R12 row must keep specification links in the Spec column: {line}"
            );
            assert!(
                !cells[5].trim().is_empty(),
                "R12 disposition is empty: {line}"
            );
            let mut rest = cells[4];
            while let Some((_, after)) = rest.split_once("../spec/spec-") {
                let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
                if let Ok(spec) = digits.parse::<u32>() {
                    assert_eq!(
                        statuses.get(&spec).map(String::as_str),
                        Some("implemented"),
                        "R12 row references unimplemented spec {spec}: {line}"
                    );
                }
                rest = after;
            }
        }
    }
    assert_eq!(r8_rows, 13, "expected 13 distinct R8 ledger rows");
    assert_eq!(r12_rows, 11, "expected 11 distinct R12 ledger rows");
    assert!(
        review
            .lines()
            .any(|line| line.trim_start().starts_with("| Additional work |")),
        "historical extra R8 work must stay in a non-ID row"
    );
    for number in 1..=5 {
        let id = format!("R10-{number:02}");
        let line = review
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        let mut numbers = Vec::new();
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("../spec/spec-") {
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(spec) = digits.parse::<u32>() {
                numbers.push(spec);
                assert_eq!(
                    statuses.get(&spec).map(String::as_str),
                    Some("implemented"),
                    "{id} references spec {spec}, which is not implemented"
                );
            }
            rest = after;
        }
        assert!(!numbers.is_empty(), "{id} must link its implementing spec");
        assert!(
            numbers.contains(&(443 + number)),
            "{id} should reference spec {}",
            443 + number
        );
    }
    for number in 1..=5 {
        let id = format!("R11-{number:02}");
        let line = review
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("| {id} |")))
            .unwrap_or_else(|| panic!("review-response.md is missing {id}"));
        let mut numbers = Vec::new();
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("../spec/spec-") {
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(spec) = digits.parse::<u32>() {
                numbers.push(spec);
                assert_eq!(
                    statuses.get(&spec).map(String::as_str),
                    Some("implemented"),
                    "{id} references spec {spec}, which is not implemented"
                );
            }
            rest = after;
        }
        assert!(!numbers.is_empty(), "{id} must link its implementing spec");
        assert!(
            numbers.contains(&(449 + number)),
            "{id} should reference spec {}",
            449 + number
        );
    }
}

#[test]
fn specification_status_and_readiness_documents_are_consistent() {
    let spec_dir = root().join("spec");
    let mut specs = Vec::new();
    for entry in fs::read_dir(&spec_dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        if !name.starts_with("spec-") || !name.ends_with(".md") {
            continue;
        }
        let number: u32 = name["spec-".len()..]
            .split('-')
            .next()
            .expect("spec number")
            .parse()
            .expect("numeric spec number");
        specs.push((number, name));
    }
    assert!(!specs.is_empty(), "no specification files found");
    let latest = specs.iter().map(|(number, _)| *number).max().unwrap();
    let index = fs::read_to_string(spec_dir.join("README.md")).unwrap();
    for (_, name) in &specs {
        assert!(
            index.contains(&format!("]({name})")),
            "spec/README.md does not index {name}"
        );
    }
    for line in index
        .lines()
        .filter(|line| line.trim_start().starts_with("| ["))
    {
        let cells: Vec<&str> = line.split('|').collect();
        if cells.len() < 4 {
            continue;
        }
        let status = cells[3]
            .trim()
            .trim_matches('*')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        assert!(
            matches!(
                status.as_str(),
                "implemented" | "retired" | "plan" | "in" | "blocked" | "backlog"
            ),
            "unrecognized spec index status in line: {line}"
        );
    }
    for stale in [
        "Pending plan specs",
        "implementation pending",
        "Chrome view model slice (sidebar/content pending)",
    ] {
        assert!(
            !index.contains(stale),
            "spec/README.md still contains stale status text: {stale}"
        );
    }
    for readiness in [
        "Designed",
        "Implemented",
        "Build verified",
        "Integration verified",
        "Runtime verified",
        "Operationally verified",
        "Deferred",
    ] {
        assert!(
            index.contains(readiness),
            "spec/README.md is missing readiness vocabulary: {readiness}"
        );
    }
    let agents = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    for removed in ["legacy loopback HTTP/1.1 parser/formatter", "serve_once"] {
        assert!(
            !agents.contains(removed),
            "AGENTS.md still describes a removed component: {removed}"
        );
    }
    let docs_index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    let marker = "spec-0001` .. `spec-";
    let start = docs_index
        .find(marker)
        .expect("docs/index.md current spec range")
        + marker.len();
    let claimed: u32 = docs_index[start..]
        .split('`')
        .next()
        .expect("range end")
        .parse()
        .expect("numeric range end");
    assert_eq!(
        claimed, latest,
        "docs/index.md current spec range ends at spec-{claimed}, latest file is spec-{latest}"
    );
}

#[test]
fn recent_e2ee_crate_and_native_portal_docs_are_consolidated() {
    let guide = fs::read_to_string(root().join("docs/technical-study-guide.md")).unwrap();
    for required in [
        "## 24. Encrypted desktop editing, MLS sharing and recovery (R19)",
        "## 25. Workspace crates, native-first portal and E2EE benchmark",
        "crates/ion-e2ee",
        "crates/ion-contract",
        "crates/ion-client",
        "crates/ion-server",
        "mls_history_retention_marks_stale_device_for_recovery_and_readmits_it",
        "encrypted_editor_scheduled_refresh_uses_incremental_catalog",
        "E2EE production disclaimer",
        "tests/e2ee_perf.rs",
        "ADR-032",
    ] {
        assert!(
            guide.contains(required),
            "technical study guide missing recent section {required}"
        );
    }
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    assert!(!readme.contains("optional Web Push"));
    assert!(!readme.contains("ION_OF_NOTES_VAPID_KEY_FILE"));
    let architecture = fs::read_to_string(root().join("docs/architecture.md")).unwrap();
    assert!(architecture.contains("ion-contract/src/{lib,url}.rs"));
    assert!(architecture.contains("ion-e2ee/src/{lib,crypto,e2ee,sharing}.rs"));
    assert!(!architecture.contains("contract.rs      v2 versioning"));
    let contract = fs::read_to_string(root().join("docs/api-contract.md")).unwrap();
    assert!(contract.contains("/api/v2/e2ee/catalog"));
    assert!(!contract.contains("browser-push delivery"));
    assert!(readme.contains("docs/operations/packaging.md"));
    assert!(readme.contains("smoke-android-node.sh"));
    assert!(readme.contains("safe area") && readme.contains("emoji picker"));
    assert!(!readme.contains("Physical\n  devices, IME composition and accessibility still need"));
    assert!(guide.contains("How does client server-endpoint failover work"));
}

#[test]
fn client_distribution_and_portal_boundaries_are_documented() {
    let policy = fs::read_to_string(root().join("docs/operations/client-distribution.md"))
        .expect("client distribution policy exists");
    for required in [
        "native-first",
        "Windows desktop",
        "Linux desktop",
        "Android",
        "Browser",
        "administrative portal",
        "does not",
        "recovery key",
        "0667–0668",
    ] {
        assert!(
            policy.contains(required),
            "client policy missing {required}"
        );
    }
    for path in [
        "README.md",
        "docs/architecture.md",
        "docs/operations/deployment.md",
        "docs/security/upload-security.md",
    ] {
        let text = fs::read_to_string(root().join(path)).unwrap();
        assert!(
            !text.contains("enable **Browser push**"),
            "{path} still describes browser push"
        );
        assert!(
            !text.contains("browser UI at `/app`"),
            "{path} still describes the retired editor"
        );
    }
}

#[test]
fn e2ee_status_matrix_is_current_and_non_contradictory() {
    let e2ee = fs::read_to_string(root().join("docs/security/e2ee.md"))
        .expect("docs/security/e2ee.md exists");
    assert!(
        !e2ee.contains("Desktop encrypted page sharing is unavailable"),
        "the retired availability contradiction must stay fixed"
    );
    assert_eq!(
        e2ee.matches("and workspace-change handling.").count(),
        1,
        "duplicated editor sentence must stay removed"
    );
    for row in [
        "| Title editing | Implemented |",
        "| Plain text block editing | Implemented |",
        "| Snapshot sharing via MLS | Experimental |",
        "| Removed-device readmission | Fixed |",
        "| Simultaneous encrypted editing | Pending |",
        "| MLS-integrated encrypted attachments | Pending |",
        "| Recovery after all devices lost | Declared loss unless another device has MLS state |",
        "| Production E2EE | Supported by project decision (disclaimer; independent audit pending) |",
    ] {
        assert!(e2ee.contains(row), "missing E2EE status row: {row}");
    }
    for evidence in [
        "spec 0645",
        "spec 0660",
        "spec 0661",
        "spec 0663",
        "spec 0670",
    ] {
        assert!(
            e2ee.contains(evidence),
            "missing consolidated evidence {evidence}"
        );
    }
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    for required in [
        "E2EE production disclaimer",
        "independent third-party cryptographic audit",
        "recovery key",
    ] {
        assert!(
            readme.contains(required),
            "README missing E2EE disclaimer text: {required}"
        );
    }
}

#[test]
fn r20_release_policy_and_documentation_are_consistent() {
    let agents = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    assert!(
        !agents.contains("browser UI served from Axum at `/app`"),
        "AGENTS.md must describe the administrative portal, not the retired editor"
    );
    assert!(agents.contains("administrative portal assets and security headers"));
    let e2ee = fs::read_to_string(root().join("docs/security/e2ee.md")).unwrap();
    assert!(e2ee.contains("Product support vs technical verification (spec 0691)"));
    assert!(e2ee.contains("not a deployment gate under the spec 0670 decision"));
    let adr =
        fs::read_to_string(root().join("docs/adr/adr-030-e2ee-final-architecture.md")).unwrap();
    assert!(adr.contains("Amendment (spec 0691)"));
    let review = fs::read_to_string(root().join("docs/review-response.md")).unwrap();
    assert!(
        review.contains("Historical R18 gate (superseded by spec 0670; clarified by spec 0691)")
    );
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    assert!(!readme.contains("IME preedit, TalkBack, unacknowledged-edit recovery"));
    let packaging = fs::read_to_string(root().join("docs/operations/packaging.md")).unwrap();
    assert!(packaging.contains("Verified Android package (spec 0695)"));
    assert!(packaging.contains("3640ac292ae7eeb6ca6ff80712cc4c0c2b8e4d5c"));
    assert!(packaging.contains("0336fb2a398c7f58be529b25279be6ec8dbff11dac392a8f5ace90f15f2428d9"));
    let physical =
        fs::read_to_string(root().join("docs/operations/android-physical-validation.md")).unwrap();
    assert!(physical.contains("Spec 0695 packaged APK validation"));
    assert!(physical.contains("package-talkback-actions.log"));
}

#[test]
fn e2ee_threat_model_and_protocol_decision_are_documented() {
    let e2ee = fs::read_to_string(root().join("docs/security/e2ee.md"))
        .expect("docs/security/e2ee.md exists");
    let lower = e2ee.to_lowercase();
    for required in [
        "conventional",
        "e2ee",
        "mls",
        "openmls",
        "hpke",
        "rfc 9420",
        "rfc 9180",
        "reduced trust",
        "web",
        "metadata",
        "device compromise",
        "recovery key",
        "rollback",
        "equivocation",
        "granular",
    ] {
        assert!(
            lower.contains(required),
            "E2EE threat model is missing {required}"
        );
    }
    let adr = fs::read_to_string(root().join("docs/adr/adr-029-e2ee-protocol.md"))
        .expect("ADR-029 exists");
    for required in ["OpenMLS", "HPKE", "RFC 9420", "RFC 9180", "reduced trust"] {
        assert!(adr.contains(required), "ADR-029 missing {required}");
    }
    let index = fs::read_to_string(root().join("docs/index.md")).unwrap();
    assert!(index.contains("docs/security/e2ee.md"));
    assert!(index.contains("adr-029-e2ee-protocol.md"));
    let warning = fs::read_to_string(root().join("src/server/web/assets/portal.html")).unwrap();
    assert!(
        warning.contains("Administrative portal only")
            && warning.contains("native desktop or Android client"),
        "portal must state its administrative and native-client trust boundary"
    );
}

#[test]
fn documentation_layout_uses_four_digit_specs_and_one_r18_ledger() {
    let root = root();
    for entry in fs::read_dir(root.join("spec")).unwrap() {
        let name = entry.unwrap().file_name();
        if let Some(rest) = name.to_str().unwrap().strip_prefix("spec-") {
            let number = rest.split('-').next().unwrap();
            assert_eq!(number.len(), 4, "wrong identifier width in {name:?}");
            assert!(number.bytes().all(|byte| byte.is_ascii_digit()));
        }
    }
    assert!(root.join("docs/adr/adr-029-e2ee-protocol.md").is_file());
    for entry in fs::read_dir(root.join("docs")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(!name.to_str().unwrap().starts_with("adr-"));
    }
    assert!(!root.join("docs/r18-verification.md").exists());
    let findings = fs::read_to_string(root.join("docs/review-findings.md")).unwrap();
    assert!(findings.contains("review-response.md#r18-verification-and-release-decision"));
    let threat_model = fs::read_to_string(root.join("docs/security/e2ee.md")).unwrap();
    assert!(threat_model.contains("../review-response.md#r18-verification-and-release-decision"));
    let ledger = fs::read_to_string(root.join("docs/review-response.md")).unwrap();
    for number in 1..=17 {
        assert_eq!(ledger.matches(&format!("| R18-{number:02} |")).count(), 1);
    }
    for evidence in [
        "Production gate remains blocked",
        "Independent cryptographic review",
        "Rollout evidence",
        "smoke-recovery.sh",
        "smoke-images.sh",
    ] {
        assert!(ledger.contains(evidence));
    }
}
