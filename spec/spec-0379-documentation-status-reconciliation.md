# Spec 379 - Documentation status reconciliation

Reconcile the documentation with the actual repository state: spec range and
test counts, backlog items that are already implemented, resolved findings in
the review/requirements ledgers, spec-016 plan status and the new pending specs
347–378. This is a documentation-only change validated by the repository's doc
checks.

## Purpose and scope

- `docs/index.md`: update spec range (currently says 001–290), test counts,
  architecture/feature summary linking implemented specs through the current
  one, ADR list (including ADR-020 and any later ADR) and documentation hub
  links.
- `docs/backlog.md`: mark/remove implemented items (subpage list, Library peek,
  delete descendants, sidebar new-page removal, Library context menu, emoji/
  icon picker, upload, etc.) with their implementing specs; point remaining
  items to the named pending specs instead of "Not started" where appropriate.
- `docs/review-findings.md` and `docs/requirements.md`: update resolved
  historical entries as appropriate (invite message status, typing debounce
  now 5 s/spec 340 vs older 1 s references, browser upload pending spec 350,
  multi-node deferred group) without rewriting history; preserve dated notes.
- `spec/README.md`: index status rows for specs 347–379 (plan/blocked as
  chosen; multi-node specs remain unnumbered/planned in the roadmap until
  detailed), work-status rows (spec-016 B3 still blocked; new spec pointers),
  and remove stale "work status" entries that conflict with current state.
- Cross-check counts/range claims in `README.md`, `AGENTS.md` and docs hub;
  keep commands and links valid. Mark multi-node as intentionally deferred, not
  silently absent; keep Android/Web UI ADR links current.
- Out of scope: implementing pending specs, rewriting historical specs/dated
  review entries, changing behavior or code.

## Evidence

- Pending list explicitly reports: `docs/index.md` still says "specs 001–290"
  and old test counts; `docs/backlog.md` lists implemented items as not
  started; `docs/review-findings.md`/`docs/requirements.md` retain resolved
  items (invite message, 1 s debounce in spec 329 vs current spec 340).
- `spec/README.md` has status rows through 346; `docs/index.md` and backlog
  read during this planning session showed the stale ranges/statuses.
- Documentation checks: `tests/docs.rs`, `scripts/bash/check-docs.sh`/`.ps1` and
  `cargo test` documentation tests validate links/Mermaid/tables.

## Acceptance criteria

- Given `docs/index.md`, when read, then its spec range, implemented-feature
  summary, ADR list and test counts reflect the actual repository state (counts
  verified by running the documented test commands, not estimated).
- Given `docs/backlog.md`, when inspected, then no item already implemented is
  still presented as "Not started"; each remaining item references its pending
  spec number or is explicitly out of scope/deferred.
- Given `docs/review-findings.md` and `docs/requirements.md`, then resolved
  findings/old pending statements have updated status notes with spec
  references (invite message, debounce 5 s, browser upload spec, etc.) while
  preserving historical context; no contradictory "pending" claims remain.
- Given `spec/README.md`, then specs 347–379 are listed with accurate status
  (plan; multi-node specs documented as deferred/unallocated) and stale work-
  status entries are corrected; every linked file exists.
- Given the docs, then `scripts/check-docs`/`tests/docs.rs` pass (links, Mermaid
  fences, tables) and any test counts cited match the commands run.
- Given AGENTS/README/docs hub, then module/feature summaries do not contradict
  current code (where code changed in this batch, updated accordingly).

## Test scenarios (written before implementation)

1. `tests/docs.rs` and `scripts/check-docs.*`: links, tables, Mermaid fences
   and cross-references all valid.
2. Manual verification: run the recorded test commands and compare counts with
   `docs/index.md`/`README.md`; grep for stale strings (`001..290`, "Not
   started", old debounce) to confirm updates.
3. Spec index check: every `spec/spec-*.md` has an index row (including new
   plan specs) and every row points to an existing file.

## Design

- Documentation-only; use dated/status notes rather than rewriting history.
  Prefer small targeted edits per document, then run doc checks. If counts are
  unstable due to optional/desktop suites, state the exact command and profile
  used rather than a bare number.

## Plan

- [ ] Inventory stale claims/statuses across index/backlog/review/requirements/
      spec README/AGENTS/README.
- [ ] Update spec range, ADR list, counts and pending-spec pointers.
- [ ] Fix backlog/review-finding/requirements statuses and spec-016 work status.
- [ ] Run docs tests/check scripts and verify links/counts.

## Verification

- Documentation tests and check scripts pass; grep confirms stale range/status
  strings are gone; counts cite reproducible commands; spec index covers all
  spec files.
