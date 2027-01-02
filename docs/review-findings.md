# Review findings — ion-of-notes

**Historical assessment.** Statements below describe the reviewed revision.
For current email and reset support see [authorization](security/authorization.md).
For later corrections and remaining issues see the [current open findings](review-response.md#current-open-findings).

This document records the findings of the full documentation and architecture
review performed on 2026-11-08 (spec-029). It is deliberately candid: a
finding is a gap between what the project claims and what it actually does, or
between two documents that disagree.

Findings about the **original product** are not here; they belong in
`docs/research/api-observations.md` and `docs/research/unknowns.md`, with an evidence level. This
file is about **our** repository.

## 1. Method

1. Read every Markdown file in the repository (`README.md`, `AGENTS.md`,
   `CHANGELOG.md`, `docs/*`, `spec/*`).
2. Cross-check each claim against the code and the test suite.
3. Run `cargo test --all-targets`, clippy and `cargo fmt --check`.
4. Record each discrepancy with severity, evidence and resolution.
5. Fix documentation drift in spec-029; leave code gaps as scoped follow-ups.

```mermaid
flowchart LR
    READ[Read every Markdown file] --> CHECK[Cross-check claims with code]
    CHECK --> RUN[Run tests, clippy, fmt]
    RUN --> CLASSIFY{Drift or gap?}
    CLASSIFY -->|documentation drift| FIX[Fix in spec-029]
    CLASSIFY -->|code gap| BACKLOG[Record as follow-up]
    CLASSIFY -->|clean-room question| UNKNOWN[Record in unknowns]
    FIX --> VERIFY[Re-run tests and links]
    BACKLOG --> REPORT[This document]
    UNKNOWN --> REPORT
```

## 2. Summary

| Severity | Count | Meaning |
| -------- | ----: | ------- |
| High | 4 | A document stated something materially false about the implementation or scope. |
| Medium | 7 | A document was stale, misleading or missing an important caveat. |
| Low | 7 | A broken reference, outdated count, or missing explanation. |
| Code follow-up | 10 | Real gaps in the product that are out of scope for a documentation pass. |

All high/medium/low documentation findings below were **resolved in spec-029**
unless marked otherwise. The public-API gaps found in B4 are separate and are
listed in §5; they are planned in specs 030–038.

## 3. Documentation findings

### RF-D01 — Non-functional requirements were inside a functional section

- **Severity:** high
- **Evidence:** `docs/requirements.md` §1.17 contained NFR-10 … NFR-15 after
  FR-77, while §2 "Non-functional requirements" ended at NFR-09.
- **Impact:** the requirement map and any tool that reads sections would
  misclassify six non-functional requirements.
- **Resolution:** NFR-10 … NFR-15 moved into §2; the requirement → spec map was
  updated and a new NFR-16 was added for documentation upkeep.

### RF-D02 — Requirement statuses contradicted implemented specs

- **Severity:** high
- **Evidence:**
  - FR-68 said localization was "planned, spec-016 A6"; `spec-028` implemented
    it and `tests/i18n.rs` exists.
  - FR-71 still said settings row filtering was "planned"; A9 is genuinely not
    implemented, so the status must stay open but the wording was ambiguous.
  - FR-57 described page actions without version history, which spec-015 added.
  - FR-02 omitted the page flags added by specs 014/026 (`locked`,
    `available_offline`, `show_toc`, `discussions`, `inline_comments`,
    `archived`, `comments`).
  - FR-73 said Library rows were placeholders; spec-024 made them real.
- **Impact:** a reader could not tell what is built.
- **Resolution:** statuses and descriptions updated; FR-71 is explicitly marked
  **open (spec-016 A9)**.

### RF-D03 — ADR-003 described collaboration persistence as future work

- **Severity:** high
- **Evidence:** ADR-003 §7 said "Store … + `CollabStore` for accounts/shares/log"
  and the consequences said "a dedicated `CollabStore` port is the next
  persistence step". `spec-019` implemented it (`JsonCollabStore`, `collab.json`,
  restart restore, failing-store `500`).
- **Impact:** the ADR understated the implemented system and contradicted
  `README.md`.
- **Resolution:** ADR-003 gained an implementation-status section and corrected
  consequences; export ownership now points at `src/collab/export.rs`.

### RF-D04 — ADR-004 said the UI had "seven cohesive modules"

- **Severity:** high
- **Evidence:** ADR-004 consequences said `src/ui` had seven modules. Specs
  017/018 and later feature specs produced `ui/commands`, `view`, `input`,
  `apply`, `render/*`, `dialogs/*`, `widgets`, `switcher`, `page_icon`,
  `edit_queue`, `invite`, `library_filter`, `search_cache`, `settings_search`,
  `palette`, `icons`, plus onboarding/templates dialogs.
- **Impact:** the document gave a false picture of the codebase size and shape.
- **Resolution:** ADR-004 now distinguishes the decision (split by
  responsibility) from the current module count and points at
  `docs/architecture.md`.

### RF-D05 — API observations used an outdated requirement range

- **Severity:** medium
- **Evidence:** `docs/research/api-observations.md` cited "FR-01..FR-71"; the
  requirements now run to FR-77, and the implementation status of members,
  shares, versions and collaboration persistence changed.
- **Impact:** the inventory looked older than the code.
- **Resolution:** range updated, implementation-status section added, change
  log extended with the 2026-11-08 review.

### RF-D06 — Unknowns ledger reported "65 tests" and stale U-06 progress

- **Severity:** medium
- **Evidence:** `docs/research/unknowns.md` ended with "65 tests"; the suite now has 252.
  U-06 still said version history was only planned, while spec-015 implemented
  it and spec-026 added archive/discussions.
- **Impact:** a reader could not tell which page actions are real.
- **Resolution:** current status section rewritten for 2026-11-08; U-06 and
  U-08 updated; U-09 keeps the strict-scope decision explicit.

### RF-D07 — Visual inventory listed implemented surfaces as gaps

- **Severity:** medium
- **Evidence:** the earlier visual inventory "Gaps" said onboarding,
  template library, comments/discussions, archive, offline management and the
  multi-email sharing dialog were "not fully implemented". Specs 023–028
  implemented them.
- **Impact:** the gap list understated the product and hid the real remaining
  gaps.
- **Resolution:** gap section rewritten: implemented vs remaining (AI agents,
  Mail & Calendar, richer Library tabs, block-anchored comments, move-to,
  analytics, custom templates, persisted language choice).

### RF-D08 — spec-016 plan checkboxes were stale

- **Severity:** medium
- **Evidence:** A1, A2, A3, A4, A6, A7, A8 and A10 were implemented by specs
  019–022 and 028 but remained unchecked. A9 is still open. B3 is blocked, not
  merely unchecked. B4/B5 are pending on public API input.
- **Impact:** the plan could not be used to see what remains.
- **Resolution:** checkboxes and status notes updated; A9, B3, B4/B5 are
  explicit.

### RF-D09 — spec-014 plan checkboxes were all unchecked

- **Severity:** medium
- **Evidence:** spec-014's 15 plan items were implemented across spec-014,
  spec-015 and later specs, but every box was empty.
- **Impact:** the spec looked unstarted.
- **Resolution:** plan marked complete with a note that settings row filtering
  moved to A9 and version-history depth moved to spec-015/026.

### RF-D10 — spec-002 described tests inside `src/model.rs`

- **Severity:** low
- **Evidence:** spec-002 plan step 1 said "Write the ten tests above in
  `src/model.rs` (`#[cfg(test)]`)". Spec-008 moved all tests to `tests/`.
- **Impact:** the historical plan contradicted the current rule.
- **Resolution:** added a historical note pointing at `tests/model.rs` and
  spec-008.

### RF-D11 — spec-011 said `CollabStore` was out of scope

- **Severity:** low
- **Evidence:** spec-011 listed "a `CollabStore` persistence adapter" as out of
  scope; spec-019 implemented it.
- **Impact:** the historical scope note was no longer true.
- **Resolution:** added a status note that spec-019 closed that item.

### RF-D12 — spec-008 test list was frozen at the original layout

- **Severity:** low
- **Evidence:** spec-008 listed nine test files; the suite now has 17 test
  crates.
- **Impact:** the list was a snapshot, not a current map.
- **Resolution:** added a note that `docs/testing.md` owns the current map.

### RF-D13 — README architecture list was incomplete

- **Severity:** low
- **Evidence:** README listed most modules but omitted `templates.rs`,
  `collab/export.rs` (mentioned later), onboarding/templates dialogs, and the
  new documentation hub.
- **Impact:** a newcomer missed entry points.
- **Resolution:** README now points at `docs/index.md`, lists the current
  modules and the documentation map.

### RF-D14 — AGENTS module tree was incomplete

- **Severity:** low
- **Evidence:** AGENTS omitted `ui/dialogs/onboarding.rs`,
  `ui/dialogs/templates.rs`, `tests/collab_store.rs`, `tests/i18n.rs`,
  `tests/templates.rs`; the API table omitted
  `GET /api/pages/{id}/versions`.
- **Impact:** agents could create duplicate files or miss the version route.
- **Resolution:** tree and API table updated; docs-maintenance list extended.

### RF-D15 — ADR-005 status did not reflect B1/B2 completion

- **Severity:** low
- **Evidence:** ADR-005 was "Accepted" but did not say B1/B2 were done, B3 was
  blocked, or B4/B5 were pending. The log had that information, the ADR did
  not.
- **Impact:** a reader of the ADR alone could not tell the current phase.
- **Resolution:** added a status/phase section and a link to the clean-room
  guide.

### RF-D16 — ADR-001 context described a single-user local app

- **Severity:** low
- **Evidence:** ADR-001 context said "one user, no accounts, no cloud services";
  the direction changed in ADR-003.
- **Impact:** the historical context was easy to misread as current.
- **Resolution:** the existing update note was expanded with the current v1
  status (loopback + JSON; Axum/PostgreSQL still future).

### RF-D17 — No single entry point for contributors

- **Severity:** medium
- **Evidence:** the repo had requirements, ADRs and 28 specs, but no index that
  said what to read in which order, no testing guide, no glossary, no API
  contract reference and no clean-room guide.
- **Impact:** onboarding depended on reading everything.
- **Resolution:** added `docs/index.md`, `docs/architecture.md`,
  `docs/contributor-guide.md`, `docs/testing.md`, `docs/glossary.md`,
  `docs/api-contract.md`, `docs/research/clean-room.md`, `spec/README.md` and this file.

### RF-D18 — Visual evidence was undercounted as "29 pictures"

- **Severity:** medium
- **Evidence:** the full supplied reference set contains **98** pictures
  (`1`–`29` original, `30`–`98` later build), with **72** additional later-build
  pictures. Many documents, `AGENTS.md` included, said only "the 29 pictures"
  were the visual source of truth.
- **Impact:** a contributor could miss 69 reference pictures and 72 additional
  pictures that show the later surfaces (new-tab switcher, Add members, Library
  tabs, onboarding, templates, AI/agents, icon/slash pickers).
- **Resolution:** visual review now uses the reference pictures supplied with
  the task prompt, and current docs no longer point to local image folders.
  Historical specs and changelog entries keep "29" because that was the set at
  the time.

## 4. Code and product findings (follow-ups, not doc bugs)

These are real gaps found while checking the docs. They are **not** fixed by a
documentation pass; each needs its own spec.

| # | Finding | Impact | Suggested next step |
| - | ------- | ------ | ------------------- |
| RF-C01 | ~~Settings search filters the navigation rail, not the rows inside the open section (spec-016 A9).~~ | A search can highlight a section but still show unrelated rows. | **Resolved:** per-page row table and filtered rendering (spec-016 A9). |
| RF-C02 | ~~Auth/sessions, password hashing and Bearer tokens are decided (ADR-003) but not implemented.~~ | The loopback server has no authentication; it is local-only by design. | **Resolved:** Argon2id accounts, opaque sessions and SQLite (spec-039). |
| RF-C03 | ~~The WebSocket/CRDT real-time channel is a contract (`GET /api/realtime`) but no server runs it.~~ | "Real-time editing" is a decided target, not a working feature. | **Server-side resolved:** WebSocket feed (spec-040) and Yrs text merge (spec-042); the egui editor adapter is staged. |
| RF-C04 | Invite messages are captured in UI state but not sent (`MemberDraft` has no message field). | **Resolved spec-354:** v2 invitation input carries and validates the message into the email body; control characters rejected and line endings normalized. | Add `message` to `MemberDraft` or remove the field from the UI. |
| RF-C05 | Inline comments persist a flag but not block anchors. | The UI must explain that anchors are not implemented. | Block-anchor model + tests. |
| RF-C06 | Workspace deletion is disabled. | **Resolved spec-355:** local danger-zone confirmation uses trimmed exact name matching and ordered catalog deletion; remote/last-workspace refusals are explicit. | Decide destructive-flow semantics before enabling. |
| RF-C07 | Move-to, Updates & analytics, Suggest edits, Notify me and the Library AI/Agents/Templates views are placeholders. | **Partly resolved (spec-356/357):** Move to is a real authorized endpoint/client action, Notify me uses real page follows, Templates opens the starter dialog, and unsupported "soon"/AI/Agents placeholders were removed. | One spec per real surface, or keep as explicitly out of scope. |
| RF-C08 | The server has no pagination or sorting; every list is a full snapshot. | **Resolved (spec-031/359):** v2 lists use opaque cursors with filtered `has_more` semantics and query-bound cursors. | Add cursor/pagination when a real deployment needs it. |
| RF-C09 | The full `PUT /api/workspace` fallback records versions for every changed page. | A structural change can create many snapshots. | Accept for now; revisit with diff-based versions. |
| RF-C10 | The selected language is not persisted across restarts. | A user must reselect it each run. | Persist locale in `WorkspaceSettings` or local config. |

## 5. Public API gap analysis (B4)

The public Notion API review (`docs/research/public-api-analysis.md`, ADR-006) found
gaps between our v1 contract and a mature workspace API. These are **planned**,
not documentation bugs; each has a spec.

| # | Gap | Impact | Spec |
| - | --- | ------ | ---- |
| RF-P01 | No version header, structured errors, request IDs or capabilities | Weak compatibility and observability; coarse permissions | 030 |
| RF-P02 | List endpoints return full arrays | No scale or stable traversal | 031 |
| RF-P03 | Blocks are flat plain text with no metadata or children | Cannot represent real workspace content | 032 |
| RF-P04 | `TableRow` has four strings and no property schema | No typed databases, relations or rollups | 033 |
| RF-P05 | No database/data-source split or view objects | No multi-source databases or saved views | 033/034 |
| RF-P06 | Comments are page-only plain text | No block comments, discussions or attachments | 035 |
| RF-P07 | No user object beyond `Member` | No person/bot distinction, avatar or capability-filtered profile | 035 |
| RF-P08 | No file object or upload lifecycle | No attachments, covers or media | 035 |
| RF-P09 | No webhooks or event delivery | External systems cannot react to changes | 036 |
| RF-P10 | No rate, size or block limits | A large request or tight loop can exhaust the server | 037 |
| RF-P11 | No explicit unsupported-type representation | New block/view types could be silently lost | 032/034 |
| RF-P12 | Legacy `Block.text`/`TableRow` need migration | A v2 model could lose v1 data | 032/033 |

**Status (2026-11-08):** RF-P01 is implemented by spec-030 (`/api/v2`,
`ApiError`, capabilities, request IDs), RF-P02 by spec-031 (`ListResponse`,
opaque cursors), RF-P03 by spec-032 (rich text, block metadata/children,
block endpoints), RF-P04 by spec-033 (typed properties, databases, data
sources, row migration), RF-P05 by spec-034 (view CRUD, filters/sorts,
board/calendar grouping), RF-P06–RF-P08 by spec-035 (comments, users, file
uploads), RF-P09 by spec-036 (webhook subscriptions, signatures, retries and
all documented event types) and RF-P10 by spec-037 (rate, request-size and
block limits, retry guidance and the operational error taxonomy).

## 6. What the review confirmed is healthy

- **Layer direction:** `model`/`collab` have no egui, socket or file types;
  `ui → client → server → model` holds.
- **Ports:** `WorkspaceApi`, `WorkspaceStore` and `CollabStore` are small and
  injected; test doubles are trivial.
- **Single write path:** `WorkspaceServer::write` bumps the version, records the
  sync entry and persists both documents.
- **Persistence safety:** atomic save, separate `workspace.json`/`collab.json`,
  storage failure → `500`.
- **Per-page writes:** PATCH + 250 ms debounce; full replace only for structural
  or settings changes.
- **Version retention:** 50 newest snapshots per page, restore records a new
  version.
- **Test discipline:** 252 integration tests, no `#[cfg(test)]` in `src/`,
  shared helpers in `tests/common/mod.rs`.
- **Quality gates:** `cargo test --all-targets`, clippy and `cargo fmt --check`
  are clean at the time of this review.
- **Clean room:** no capture, proxy, source map or decompilation artifact is in
  the repository; the strict B1 scope is recorded consistently.

## 7. Documentation rules adopted by this review

1. Every document states its **status** and **date** when it is a decision or a
   snapshot.
2. Historical documents (retired specs, past plans) keep a short **status note**
   at the top instead of being silently rewritten.
3. Requirement statuses use one vocabulary: **implemented**, **open**,
   **planned**, **retired**, **blocked**.
4. Counts (tests, modules, routes) live in one place (`docs/testing.md`,
   `docs/architecture.md`) and are linked, not copied everywhere.
5. A new route or DTO updates `docs/api-contract.md`; a new module updates
   `AGENTS.md` and `docs/architecture.md`; a new term updates
   `docs/glossary.md`.
6. Clean-room claims cite an evidence level and a log entry.
7. Mermaid diagrams are preferred for flows and relationships, but the prose
   must stand alone if the diagram fails to render.

## 8. Follow-up queue

| Priority | Item | Owner document |
| -------- | ---- | -------------- |
| Done | v2 foundation (versioning, errors, capabilities) | `spec-030` |
| Done | Cursor pagination | `spec-031` |
| Done | Rich text and block metadata/children | `spec-032` |
| Done | Page properties and data sources | `spec-033` |
| Done | Views | `spec-034` |
| Done | Comments, users and files | `spec-035` |
| Done | Webhooks and event delivery | `spec-036` |
| Done | Limits and retry policy | `spec-037` |
| Done | Axum web server and B5 contract suite | `spec-038` |
| Done | Sessions, Argon2id and SQLite storage | `spec-039` |
| Done | WebSocket change feed and presence | `spec-040` |
| Done | TLS webhooks and shared rate limits | `spec-041` |
| Done | Yrs CRDT text merge | `spec-042` |
| Done | Client Yrs and awareness cursors | `spec-043` |
| Done | Remote WebSocket desktop transport | `spec-044` |
| Done | Server login and settings UI | `spec-045` |
| Done | Settings row filtering (A9) | spec-016 |
| Later | Persist the selected language | spec-028 follow-up |
| Later | Send or remove the invite message | spec-023 follow-up |
| Later | Block-anchored inline comments | spec-035 |
| Later | Production auth + WebSocket/CRDT adapters | ADR-003 |

## 9. Modularity review (2026-11-10)

This is a focused follow-up to the 2026-11-08 review. It checks one question:
do the largest modules still hold **one coherent responsibility**, or did later
feature specs collapse several responsibilities back into a single file? It is
not a line-count audit; the rule from ADR-004 (split by responsibility, not by
line count) still governs.

### 9.1 Measurements

| File | Lines | Responsibilities found |
| ---- | ----: | ---------------------- |
| `src/server.rs` | 3,458 | transport-neutral contract, v1 dispatch, v2 pipeline, CRDT/auth/webhook/comment/view/database/block/list use cases |
| `src/model.rs` | 2,442 | rich text, blocks, properties, databases, views, files, comments, users, pages, workspace tree |
| `src/ui/apply.rs` | 1,286 | one command loop plus workspace, page, block, sharing, settings, library, AI and tab transitions |
| `src/ui/dialogs/settings_pages.rs` | 868 | seven independent settings pages |
| `src/ui/render/content.rs` | 770 | breadcrumbs, page header, block rendering, block controls, remote cursors |
| `src/client.rs` | 831 | typed API client plus retry policy |

The `server.rs` + `server/` and `model.rs` + `model/` pairs are valid Rust
module layout. The problem is the root file, not the pair: `ui.rs` is a
55-line facade, while `server.rs` and `model.rs` are the implementation.

### 9.2 Findings

Resolved findings keep their original evidence and receive a dated resolution
instead of being deleted.

| # | Finding | Severity | Suggested next step |
| - | ------- | -------- | ------------------- |
| RF-M01 | `server.rs` no longer acts as a facade: it carries the contract, both dispatchers and eight v2 use-case families, while `server/` holds only the adapters and helpers. | High - **resolved** | `spec-046`: contract/state stays in `server.rs`; dispatch is in `server/routes/`, v2 use cases in `server/handlers/` and response helpers in `server/response.rs`. |
| RF-M02 | `model.rs` mixes ten subdomains, although `docs/architecture.md` (section 10) already names `model/rich_text.rs`, `model/block.rs`, `model/property.rs`, `model/database.rs`, `model/view.rs`, `model/comment.rs`, `model/file.rs` and `model/user.rs`. Only `diff`, `index`, `search`, `seed` and `settings` existed. | High - **resolved** | `spec-046`: the planned modules plus `page.rs` and `workspace.rs` exist; `model.rs` is declarations, re-exports and time helpers. |
| RF-M03 | `apply_commands` repeats command classification in the `force_flush` and `blocked` matches, so one new `Command` variant needs coordinated edits in three places. | Medium - **resolved** | `spec-046` centralized `forces_flush`/`blocked_when_locked`; `spec-049` added `CommandFamily` and split the state machine into `ui/apply/*` family modules behind one `apply_commands` entry point. |
| RF-M04 | `ui/dialogs/settings_pages.rs` holds seven independent pages in one file; `section_heading` and `info_row` are shared by all of them. | Medium - **resolved** | `spec-049`: one module per page under `ui/dialogs/settings_pages/`; the two helpers moved to `ui/widgets.rs`. |
| RF-M05 | `ui/render/content.rs` combines page header, block rendering, block controls and remote-cursor overlay. | Medium - **resolved** | `spec-049`: `render/content/{page,blocks,cursors}.rs`, keeping `render_content` as the entry point. |
| RF-M06 | `client.rs` is a coherent typed client, but `RetryPolicy`/`RetryDecision` is an independent policy and the v1/v2 method pairs keep growing. | Low - **resolved** | `spec-049`: extracted `client/retry.rs`; the thin resource wrappers stay in `client.rs`. |
| RF-M07 | v2 dispatch reused `handle_v1` by rewriting the path, and `required_capability` repeated route knowledge. A new route needed coordinated edits in the capability table, the v2 handler chain and the v1 fallback. | High - **resolved** | `spec-047`: v1 and v2 call shared `server::usecases`; the v1 fallback is gone; `route_capability` is public and every documented v2 route has a contract test. |
| RF-M08 | `WorkspaceServer` had roughly 30 fields spanning persistence, auth, limits, realtime, webhooks, CRDT and metrics. File splitting alone left it a god object. | Medium - **resolved** | `spec-047`: persistence, runtime limits and webhook state are grouped into `Persistence`, `Runtime` and `WebhookRuntime`; realtime and CRDT stay as single fields. |
| RF-M09 | ADR-004 says the largest files are `apply.rs`, `settings_pages.rs` and `content.rs`; at review time the largest were `server.rs` and `model.rs`. `architecture.md` (section 11) still said auth/storage were not implemented and real-time was only a contract, contradicted by specs 039-045. | Medium - **resolved** | `spec-046`: ADR-004 has a dated follow-up; `architecture.md` module map and constraints are current; historical specs keep their notes. |
| RF-M10 | `cargo test --all-targets` linked `eframe`/`egui`/`wgpu` into all 33 test binaries with full debug info. Each test PDB was 220-270 MB, and 12 parallel links exhausted a 16 GB machine even though only four test crates use the UI. | High - **resolved** | `spec-048`: the default-on `desktop` feature owns the UI stack; core tests use `--no-default-features`; `test` uses `debug = 0` and `dev` uses `line-tables-only`; incremental and default job count stay enabled. |

### 9.3 What stays as it is

- `ui/apply.rs` remains the one `apply_commands` entry point and one `Client`
  write path; the `ui/apply/*` family modules own the transitions.
- `client.rs` resource methods are thin; splitting them by noun would create
  files without a separate reason to change.
- `store.rs`, `auth.rs`, `collab.rs`, `app.rs` and `shortcuts.rs` remain
  single-responsibility modules.
- No new crate, no `domain/ application/ infrastructure/` scaffold, no
  behavior or API-contract change.

### 9.4 Proposed target shape for `spec-046`

```text
src/server.rs                 facade + Method/ApiRequest/ApiResponse/Envelope,
                              WorkspaceApi, WorkspaceServer state/config,
                              persistence
src/server/routes.rs          WorkspaceApi implementation and dispatch
src/server/routes/            v1, v2 pipeline and capability table
src/server/handlers/          auth, crdt, webhooks, comments/users/files,
                              views, databases, blocks, lists
src/server/response.rs        Envelope, json/error helpers, v1 error mapping

src/model.rs                  facade: declarations, re-exports, now_label/now_iso
crates/ion-model/src/                    rich_text, block, property, database, view, file,
                              comment, user, page, workspace
src/ui/apply/                 workspace, pages, blocks, sharing, settings,
                              library, ai, tabs behind apply_commands
src/ui/dialogs/settings_pages/  one file per settings page
src/ui/render/content/        page, blocks, cursors
```

The refactor is behavior-preserving and is guarded by the existing 252
integration tests plus `--screenshot`; the red step is the compile failure
introduced by the new module declarations.

### 9.5 Follow-up queue additions

| Priority | Item | Owner document |
| -------- | ---- | -------------- |
| Done | Server/model module split and command classification | `spec-046` |
| Done | Use-case layer between v1 and v2, capability table test | `spec-047` |
| Done | Desktop feature seam, test build profile and two-pass gate | `spec-048` |
| Done | Settings pages, page-column render, command families and retry split | `spec-049` |
| Done | Group `WorkspaceServer` state into sub-structs | `spec-047` |
| Done | Extract `client/retry.rs` | `spec-049` |

## 10. DeepWiki review (2026-11-25)

An independent DeepWiki pass described the repository at commit
`75a4587ddaeff0fd2cb4cd0d9c22410c4d03dbc5`. Its page map, adopted findings,
stale claims and open limitations are reconciled in `docs/research/wiki-findings.md`.

- **Adopted:** ports/adapters table, composition-root responsibilities,
  refactoring status, tracing span list and glossary terms.
- **Corrected as stale:** normalized SQLite, reads under the workspace lock,
  WebSocket `?token=` fallback, and the absence of registration/reset/browser
  UI.
- **Confirmed limitations:** writes remain serialized, realtime is per process,
  email verification/reset tokens are absent and the browser UI has no
  WebSocket yet.

No runtime behavior changed in this review; `spec-154` records the
documentation pass.

## Follow-up review of 0c0a480

Open findings from static inspection. See [ADR-018](adr/adr-018-desktop-lifecycle.md).

- Remote close. Hold a page save, edit again and request close. Verify both
  revisions reach the server before exit. The busy return in ui/apply.rs
  can skip the final diff requested by ui/app.rs.
- Local close. Fail a queued write after admission. Verify the window offers
  recovery before exit. The worker drains but on_exit does not check durability.
- Interrupted switch. Edit A without updating the catalog, switch to B and
  interrupt after replacing the active document but before publishing the
  catalog in src/app.rs. Reopen and verify the latest A remains recoverable.
- Member refresh. Delay or fail list_members in ui/apply.rs. Verify navigation
  remains responsive and failure stays distinct from an empty directory.

## Follow-up review of b3f44ca

Specs 247–259 addressed the four scenarios above. Regression coverage includes
tests/persistence.rs (interrupted switch), tests/remote.rs (held write on
close and directory retry), and tests/ui.rs (failed local close). The default
locked test run passed 560 tests. Native visual capture remains opt-in.

Open findings from source inspection, in priority order

1. Local open errors select an editable memory-only workspace. The ordinary
   save confirmation path can report success. Test startup and disconnect
   with an unreadable catalog, then edit, close and reopen.
2. Client replacement resets the edit baseline without the close flow's
   completion checks. Repeat the delayed second edit test with disconnect
   and connection completion, including a full local queue.
3. Catalog errors block close even after storage recovers. Exercise retry
   without a new document edit and ensure old errors cannot cross sessions.
4. Full snapshot acknowledgments still wait synchronously. Pause storage
   during a structural edit and verify frames and close deadlines advance.

See [ADR-018](adr/adr-018-desktop-lifecycle.md) for the proposed lifecycle rules.

## Fourth review at 808b987

Specs 260–276 addressed the previous recovery findings. The locked default
suite reported 578 passes. The following checks remain open from inspection.

- Hold a catalog write after a structural save and during retry. The frame
  calls confirm_catalog_revision and DesktopCatalog::publish writes JSON
  synchronously. Require subsequent frames to render while publication waits.
- Hold a workspace operation beyond the save deadline. Phase::Working has
  no deadline and a close request only sets close_after. Provide progress
  and recovery without allowing concurrent access to the same stores.
- Interrupt the operation worker before returning its handles. Verify the
  user can export the visible draft before leaving the stopped-worker view.
- Run the Unix session permission test on a Unix release runner. The release
  workflow selects the remote suite on Windows only.
- Exercise first serialization and repeated reads of a retained history in
  the real save path. Report cached bytes and latency separately from append.

### Resolution at specs 277-290

Specs 277-286, 288 and 289 addressed the five inspection checks and the
fourth-review findings above: catalog publication and retries use an ordered
background writer; delayed operations show progress and defer close without
releasing storage; stopped workers preserve the visible draft and verify the
profile on reopen; explicit session ownership removes substitute placeholders;
transition state, coordination, presentation and recovery are separated;
history encoding errors propagate explicitly; imports reconcile local failures
from the server; localized recovery controls use shared widgets; platform
session-privacy tests run in the release matrix with a protected Windows DACL;
the interaction visual matrix expanded; and the real save-path history
benchmark led to incremental SQLite version rows. Spec 290 consolidates this
ledger and reorders the performance roadmap. Residual risks and deferred
items are recorded in `docs/review-response.md`.

## Fifth review at eca37fc

The locked default suite passed 595 tests. A separate temporary integration
probe demonstrated a SQLite full-snapshot contract gap.

- Persist a CollabState with page-a revision 1 titled old. Clear its public
  versions vector, record page-a again with title new, persist and reopen.
  Both writes succeeded. The loaded title was old. The ordinary append path
  assigns increasing numbers and was not shown to produce this collision.
  See src/store/sqlite.rs lines 252–278 and [ADR-019](adr/adr-019-history-consistency.md).
- load_collab reads metadata and versions under two different connection
  locks. Exercise a commit between reads and require one coherent snapshot.
  This is a static finding, not a reproduced concurrent failure.
- Measure the full version-key scan per write at increasing history sizes.
  Spec 286 reduced snapshot encoding but still enumerates retained keys.
- The proposed spec 287 expanded WebSocket workload was absent from this
  checkout. Track separately from the completed HTTP benchmark.

## Eighteenth review at d690366

See the [R18 evidence and disposition ledger](review-response.md#r18-verification-and-release-decision) for findings R18-01 through R18-17, the local verification and the outstanding production evidence.

## R30 review disposition (specs 0776–0794)

R30's reorder, confirmation reconciliation, rejected-snapshot retry, safe PATCH
confirmation, pending-edit duplicate, logical slot, comment lifecycle/budget,
restore marker, typed comment error, architecture/conformance, benchmark and
external-validation findings are tracked in the
[R30 disposition](review-response.md#r30-disposition) and implemented in specs
0776–0794. Residual external checks are listed in
[current open findings](review-response.md#current-open-findings).


## R31 review disposition (specs 0795–0818)

R31's structural-snapshot dependency, centralized page-revision, structural
persistence, confirmation-order, conflict-autosave, subtree lifecycle, comment
submission lifecycle/classification and V2 limit findings are tracked in the
[R31 disposition](review-response.md#r31-disposition) and implemented in specs
0795–0818. The batch also added shared mutation planning and structural
adapter conformance, deterministic property and heterogeneous failure tests,
incremental remote save confirmation, shared conflict policy, operational
capacity ADR-033, semantic restore integrity, real PostgreSQL/Redis/Restic and
Linux+Android physical node failover evidence, and traceable Android package
publication. Residual Windows-native validation, independent cryptographic
audit, full external rolling/recovery rehearsals beyond those executed checks
and durable E2EE draft persistence remain explicitly listed in
[current open findings](review-response.md#current-open-findings).


## R32 review disposition (specs 0819–0838)

R32's incomplete incremental confirmation, regressive edit revisions,
unrestorable descendant restore, cleared conflict state, coarse/incorrect
conflict resolution, missing conventional UI/accessibility, PostgreSQL/Tokio
drop panic and unbound validation evidence are tracked in the
[R32 disposition](review-response.md#r32-disposition) and implemented in specs
0819–0838. The batch also added shared integrity validation and backup
verification, durable encrypted E2EE conflict drafts, a shared editing cycle,
preserved panic-checked node logs, functional Redis shared quota and real
client failover, artifact-hash-bound evidence bundles, deterministic sequence
invariants, validated confirmation and independent writer benchmarks, and a
current-build physical Android lifecycle protocol plus recovery rehearsal.
Residual external checks are stated in
[current open findings](review-response.md#current-open-findings).


## R33 review disposition (specs 0839–0858)

R33's parent/structural mutation admission, recreated page revision
tombstone, durable E2EE pending conflict copy, normalized mutation response,
successive conflict normalization, MLS local draft recovery, evidence
validation/atomic publication, gate sanitization/whitespace, per-frame private
draft read and typed conflict projection findings are tracked in the
[R33 disposition](review-response.md#r33-disposition) and implemented in specs
0839–0858. The batch also added the current-build physical Android
edit/recovery/conflict protocol, shared deterministic sequence matrix across
memory/SQLite/HTTP/PostgreSQL, E2EE frame/accumulated-confirmation/large-subtree
release benchmarks and the Docker maintenance/worker/prolonged-outage
rehearsal. Residual external checks are listed in
[current open findings](review-response.md#current-open-findings).
