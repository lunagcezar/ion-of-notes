---
name: project-sdd-workflow
description: Deliver work through the project's Spec-Driven Development workflow, including planning or writing a numbered spec, handing a spec from a planning model to an implementation model, implementing test-first, updating requirements/CHANGELOG/docs, running quality and security gates, and committing one verified spec per session. Use when starting, implementing or closing a feature, bug fix or maintenance spec in this repository.
---

# Deliver a spec end to end

The spec is the contract between the session that plans the work and the
session that implements it. The repository rules in `AGENTS.md` and the spec
template in `spec/README.md` remain authoritative; this skill turns them into
the working sequence.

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
  to `spec/README.md`. Keep one coherent session inside the spec boundary.
- Put purpose and scope, evidence, acceptance criteria in Given / When / Then
  form, test scenarios written before implementation, a short plan and task
  list, and a verification section in
  `spec/spec-NNN-<purpose>.md`.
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
  `scripts/quality.ps1` / `scripts/quality.sh`), and `cargo audit --deny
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

- Review `git status` and the staged diff; keep unrelated changes out.
- Commit the complete verified spec with a message naming its number and
  purpose. Do not start the next spec until the current one is green and
  committed.
- Push only when the user asks. Report the commit hash, checks that ran and any
  remaining gaps or next-spec options.
