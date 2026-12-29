# Spec 328 - SDD workflow skill

Add the repository-owned `$project-sdd-workflow` skill so the project's
Spec-Driven Development loop is explicit for planning and implementation
agents, including handoff between a stronger planning model and a cheaper
coding model.

## Acceptance criteria

- Given the project skills directory, when the skill is loaded, then
  `.agents/skills/project-sdd-workflow/SKILL.md` has the skills.sh frontmatter
  and covers orientation, spec authoring, red/green implementation,
  verification, documentation updates and one commit per spec.
- Given `AGENTS.md`, when an agent looks for the project workflow, then it
  points to `$project-sdd-workflow` alongside the existing review skills.
- Given the documentation gate, when it runs, then the new skill and its links
  pass the Markdown checks.

## Test scenarios and plan

1. Write the skill with the repository workflow, tool guidance and model
   handoff contract, keeping detailed rules in `AGENTS.md` and
   `spec/README.md`.
2. Register the skill in `AGENTS.md`, add this spec to the index and update
   `CHANGELOG.md`.
3. Run `scripts/powershell/check-docs.ps1`, `cargo test --locked --no-default-features
   --test docs`, and `git diff --check`.

## Verification

- `.agents/skills/project-sdd-workflow/SKILL.md` has valid skills.sh
  frontmatter (`name: project-sdd-workflow`) and covers the seven workflow
  stages from orientation through one verified commit per spec.
- `AGENTS.md` links the skill in the Project Skills section.
- `scripts/powershell/check-docs.ps1`, `cargo test --locked --no-default-features --test
  docs` and `git diff --check` pass.
