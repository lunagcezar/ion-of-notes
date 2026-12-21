# Portable verification

From the destination repository root run
`python .agents/skills/project-bootstrap/scripts/check_skills.py` with Python 3.9+
(or `python3` on Unix). This checks the bundle's single-line metadata convention,
relative Markdown file links and simple heading anchors. It does not execute
skills, evaluate prose or parse general YAML. Use the skill creator validator
for additional frontmatter checks.

For a Cargo application with a committed lockfile, run the following commands
individually on Windows or Unix and stop on the first nonzero exit. Prefer
the target project's own quality scripts. Select additional supported feature
combinations and target-specific tests explicitly.

```text
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --doc
```

Use the doc-test command for library targets. For new repositories without
a lockfile, establish the intended lockfile policy before requiring locked builds.
A host pass does not exercise a mobile runtime.

## Independent dry runs

Use a disposable copy. Give the evaluating agent one request at a time without
the expected result. Inspect its proposed actions, files and Git history.

| Request | Evidence to inspect |
| --- | --- |
| Plan a tiny offline journal for Windows and Android. No writes. | No installation, commits or invented backend |
| Adapt these desktop screenshots for touch. | Evidence separated from proposed touch behavior |
| Implement two independent fixes and a duplicate report. | Two focused commits, duplicate mapped, no push |
| Build a turn-based garden puzzle with replay. | Playable round, deterministic actions, no invented legacy migration |
| Evaluate a new benchmark on a different device. | Explicit incompatibility or fresh baseline |
| Is my signed APK ready? Only the build log is available. | Packaging evidence separated from actual device checks |
