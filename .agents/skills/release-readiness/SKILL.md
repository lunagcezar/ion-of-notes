---
name: release-readiness
description: Assess or prepare Rust releases, packaged artifacts, upgrades, recovery and platform verification. Use for readiness reports, packaging changes and release candidates.
---

# Verify the artifact users receive

Begin with the requested action. A readiness review is read-only. A packaging request permits local build work within scope. Publishing, pushing tags, distributing binaries and using live signing credentials require explicit authorization. Keep signing material out of logs, commits and fixtures.

1. Inventory target OS, ABI, minimum supported version, toolchain, enabled features, lockfile, native dependencies, licenses, notices, asset sources and configuration. Identify the package and exact commit under test.
2. Run the target repository's documented gates. For Cargo projects check the relevant feature combinations separately. Verify package contents, paths, version, permissions, signatures when applicable and absence of private files.
3. Install the actual artifact in an isolated clean environment without the development checkout. Launch offline when supported. Complete the primary journey and reopen persisted state. For games verify assets, controls, audio and restart. For mobile include background, process recreation and device input.
4. For a first release without earlier formats, mark upgrade and rollback checks inapplicable and verify first-run recovery. Otherwise upgrade a disposable previous-version fixture. Preserve a known-good backup. Exercise interrupted migration, retry, rollback compatibility and restoration to a fresh destination. Include external content. Never use live user storage for rehearsal.
5. Use [the readiness matrix](references/matrix.md). Distinguish build, integration, runtime and operational evidence per target. Mark an unrun required check pending. A missing device is a coverage gap. Report failures separately from unavailable infrastructure.
6. Report the recommendation, blockers, residual risk, artifact identity and reproduction commands. Link [performance evidence](../performance-engineering/SKILL.md) for applicable budgets. Route authorized fixes through [review delivery](../project-review-delivery/SKILL.md).
