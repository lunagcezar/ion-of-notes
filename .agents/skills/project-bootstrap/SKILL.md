---
name: project-bootstrap
description: Start a new Rust project from a product idea or initialize an existing skeleton. Use for scaffolding and first runnable milestones, including desktop, mobile and games.
---

# From request to working project

1. Inspect the intended target directory, Git state, existing instructions, Cargo workspace and CI. If this repository is reference material, work in the requested destination. Never initialize a new project over the reference. Resolve an ambiguous destination before writing. Keep existing manifests and user changes intact.
2. Use [discovery](../project-discovery/SKILL.md) for the brief and [architecture](../rust-architecture/SKILL.md) for consequential choices. Honor planning-only requests. For a reconstruction, establish permitted evidence before design. Use [clean-room reconstruction](../clean-room-reconstruction/SKILL.md) for authorized behavior references or [original design](../original-product-design/SKILL.md) for a new experience. Add [native UI](../desktop-mobile-ui/SKILL.md) or [game development](../game-development/SKILL.md) as needed.
3. Record target-specific rules using [the agent guide](references/agent-guide.md) and [lessons](references/lessons-learned.md). Adopt only applicable rules. Select a compatible toolchain and dependencies from current project constraints and official sources. Record why each nontrivial dependency is needed. Leave licensing to the owner.
4. For implementation, use Cargo to initialize the correct binary or library target if absent. Check the generated diff, ignore build products, keep secrets out of version control and verify a clean build. Establish a testable first behavior before adding domain code. Do not create empty layers for future work.
5. Exercise one useful journey end to end. For a notes app, create, edit and reopen one note. For a game, play one round, resolve the outcome and restart. Verify the earliest risky platform assumption on the actual target when available.
6. Follow [batch delivery](../project-sdd-workflow/SKILL.md#batch-delivery) through all requested milestones. Include reproducible run commands, platform evidence and open limitations. A runnable skeleton alone does not complete an implementation request.

Use [performance engineering](../performance-engineering/SKILL.md) for budgets and [release readiness](../release-readiness/SKILL.md) for distribution. See [portable verification](references/verification.md) for host checks and dry runs.

## Reuse

For planning only, make no writes. Only when asked to install these skills, preserve existing folders and copy missing skills with its relative references intact into the destination’s `.agents/skills/`. Merge guidance into an existing AGENTS.md only within scope. Keep the reference repository's changelog, spec numbering, assets, credentials and historical decisions out of the new project.
