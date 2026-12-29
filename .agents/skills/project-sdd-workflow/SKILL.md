---
name: project-sdd-workflow
description: Use for a feature set, implementation backlog, numbered specs or a single feature. Deliver the full requested batch sequentially with SDD, TDD and one local commit per verified fix or feature. Also supports explicit planning and spec handoffs.
---

# Deliver a spec end to end

The spec is the contract between the session that plans the work and the
session that implements it. The repository rules in `AGENTS.md` and the spec
template in `spec/README.md` remain authoritative; this skill turns them into
the working sequence.

## Applying this workflow outside ion-of-notes

Use the destination repository's conventions, tests and release gates. The
paths, tools, product modules and platform examples below describe ion-of-notes.
In a new repository start with a brief and a focused acceptance spec, then
add docs as decisions arise. Use the checks supported by the selected targets.
A native game may use a replay and frame capture instead of a screenshot CLI.
Keep the user's requested grouping, including one commit per phase.

## Batch delivery

A batch is one request with multiple spec cycles. Use this loop for feature
sets and for fixes handed off by [review delivery](../project-review-delivery/SKILL.md).
Explicit limits such as planning only, one item, no commits or a different
commit grouping take precedence.

1. Inventory the entire request, including acceptance checks, exclusions and
   dependencies. Keep a compact checklist mapping each item to its spec,
   status, verification and commit. Use existing specs where applicable.
   Honor user order, otherwise do prerequisites first and prioritize impact.
2. Repeat steps 1–7 below for **each** independent fix or feature. Finish its
   tests, implementation and documentation together. Keep unrelated items
   out of that commit. Link duplicate findings to the same verified fix.
3. After each local commit, record its hash and immediately continue with
   the next item in the same turn. Do not stop for routine confirmation,
   a progress report or a new prompt. Never push unless explicitly asked.
4. If interrupted, reconcile the checklist against Git history, working
   changes and current tests before resuming. Preserve prior commits.
   If genuinely blocked, record the cause and dependent items. Continue
   independent work when it can be isolated and verified. Never commit
   failing work or silently skip a requested item.
5. At milestone boundaries exercise the integrated journey, including one
   interaction between features. Summarize completed IDs, hashes, current
   work and blockers, then continue. A checklist row can be as small as
   `ID | dependency | spec | outcome | verification | commit`.
6. After the last item, check the combined result and Git status. Report
   every item with its commit and verification, or the evidence for an
   already-satisfied, excluded or blocked disposition. Identify unrun gates.

## 1. Orient before writing

- Read `AGENTS.md`, `docs/index.md`, `spec/README.md`, the relevant
  `docs/requirements.md` sections and the related specs, ADRs and review notes.
- If available, use Graphify for structure, callers, dependencies and test
  links, Serena for symbol-level checkout inspection and Code Review Graph for
  diff impact. Verify current files because graphs can be stale; fall back to
  `git grep` and direct reads when a tool is unavailable.
- Use `rtk` for token-reduced listings and logs when installed, but keep full
  command output for failures, tests and gates when the compressed output
  hides evidence.
- Reference pictures are reviewed from the task prompt; for visual work,
  generate `--screenshot` captures and compare them with the supplied pictures.
- Stop and ask only when an ambiguity materially changes scope, behavior or a
  security boundary.

## 2. Write or refresh the spec

- If the task needs a new spec, use the next free number in `spec/` and add it
  to `spec/README.md`. Keep each implementation cycle inside its spec boundary.
- Put purpose and scope, evidence, acceptance criteria in Given / When / Then
  form, test scenarios written before implementation, a short plan and task
  list, and a verification section in
  `spec/spec-NNNN-<purpose>.md`.
- Update `docs/requirements.md` first when behavior changes a requirement.
- For a model handoff, the spec must be self-contained: scope, explicit
  exclusions, acceptance criteria, affected surfaces, verification commands and
  any dependency or environment constraints. Do not rely on hidden chat
  context.
- If the user only asks for planning, requirements or a spec, stop here and
  report the open decisions instead of implementing.

## 3. Red: prove the change is needed

- Add or update integration tests in `tests/` against public interfaces; share
  fixtures through `tests/common/mod.rs`. Tests never live in `src/`.
- Use `common::temp_path`/`temp_dir` for unique files and avoid wall-clock
  assertions, fixed listeners and leaked processes.
- Run the targeted test and observe it fail for the intended reason. Record the
  red result in the spec's verification or reproduction notes.
- For configuration, packaging, documentation or dependency changes, exercise
  the relevant drift or filesystem seam (for example `tests/deployment.rs` or
  `tests/docs.rs`) and observe the failure before changing the artifact.

## 4. Green: implement the smallest coherent change

- Respect the dependency direction: `ui -> client -> server -> model`,
  `server -> store`; keep `model`, `store`, `server` and `client` free of egui
  types. Keep business rules out of presentation handlers.
- Reuse existing modules, palette tokens and layout constants instead of
  duplicating behavior. Prefer real seams and small ports over speculative
  abstractions.
- Keep the change inside the spec boundary. Preserve unrelated staged or
  untracked user work; never reset or overwrite it to make the tree clean.
- For dependency maintenance, prefer upstream crates.io releases and a
  documented, upstream-tracked audit exception over an unrecorded vendor patch.
  Keep compatibility tests and verify upstream revision, licenses and shipped
  notices when packaging changes.

## 5. Verify the real gate

- Run the smallest relevant test first, then the repository gate:
  `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`,
  `cargo clippy --all-targets --no-default-features -- -D warnings`,
  `cargo test --locked --all-targets`, `cargo test --locked --test docs` (or
  `scripts/powershell/quality.ps1` / `scripts/bash/quality.sh`), and `cargo audit --deny
  warnings` when dependencies change.
- If the change touches startup wiring, a listener, persistence across
  processes, containers or another shipped artifact, add or run a smoke test
  that exercises that artifact; record any opt-in or environment-specific
  check that was not run.
- Use the project environment where the issue is platform-specific; a Windows
  pass does not prove a Linux-only dependency or runtime path.
- Record the exact commands and outcomes in the spec's verification section.
  Never claim a check passed unless it ran in this session; state failures,
  flakiness and remaining gaps plainly.

## 6. Close the documentation loop

- Add a `CHANGELOG.md` entry naming the spec.
- Mark the spec status in `spec/README.md` and complete the spec's verification
  notes.
- Update `docs/requirements.md` for behavior changes, `docs/data-model.md` for
  entities/fields, `docs/api-contract.md` for routes/DTOs/status, ADRs for
  stack or architecture decisions, and `AGENTS.md` plus `docs/architecture.md`
  for module or dependency-direction changes.
- Update security, testing, deployment or review docs when their contracts
  change. Historical specs keep their dated decisions and status notes.

## 7. Commit one verified spec

- Compare `git status --short` and the staged diff with the starting state.
  Stage only this item's files or hunks. Preserve unrelated staged and
  unstaged edits. Avoid broad staging and verify the exact commit contents.
- Commit locally with the spec number and purpose. Confirm the hash and
  changed paths with `git show --stat -1`. Return to the batch checklist.
