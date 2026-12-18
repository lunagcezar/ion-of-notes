# Spec 322 - Deep code review skill

Add the repository-owned `$deep-code-review` skill so deep review rounds
written by other agents follow one evidence-backed format, based on the
fifth-round review report (commit `eca37fc`).

- The skill lives at `.agents/skills/deep-code-review/SKILL.md` with the
  skills.sh frontmatter and links to its report template reference.
- It covers baseline discovery, evidence levels, test and benchmark
  reporting, read-only review discipline, proposed spec numbering and the
  standard report sections from metadata through final verdict.
- `AGENTS.md` points to `$deep-code-review` for review rounds and keeps
  `$project-review-delivery` for implementing feedback.

Verify the skill frontmatter, referenced files and the documentation link
and table checks (`cargo test --test docs`).
