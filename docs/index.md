# Documentation index — ion-of-notes

This is the entry point for contributors and agents. It explains what to read,
in what order, and which document is the source of truth for each concern.

## Reusing the project skills

Start with [project bootstrap](../.agents/skills/project-bootstrap/SKILL.md)
and [portable verification](../.agents/skills/project-bootstrap/references/verification.md).
The templates and examples travel with the skills. The application-specific
toolchain, release evidence and spec history stay here.

## Start here

| You are… | Read in this order |
| -------- | ------------------ |
| New contributor | `README.md` → `docs/architecture.md` → `docs/contributor-guide.md` → `docs/testing.md` → `docs/glossary.md` |
| Studying the codebase | `README.md` → `docs/technical-study-guide.md` → `docs/architecture.md` → the linked tests and specs |
| Agent starting a task | `AGENTS.md` → `spec/README.md` → `docs/backlog.md` → `docs/architecture.md` → the relevant spec → [current open findings](review-response.md#current-open-findings) |
| Working on the server/API | `docs/api-contract.md` → `docs/security/security-hardening.md` → `docs/security/authorization.md` → `docs/research/public-api-analysis.md` → `docs/research/api-observations.md` → `docs/research/clean-room.md` → ADR-003/ADR-006/ADR-007/ADR-008/ADR-009/ADR-010/ADR-011/ADR-012/ADR-013/ADR-014/ADR-015/ADR-016 |
| Reviewing a security finding | `docs/review-response.md` → `docs/security/security-hardening.md` → `docs/security/authorization.md` → the relevant spec |
| Deploying the server | `docs/operations/deployment.md` → `compose.yml` → `Dockerfile` → `spec-050`/`spec-051` |
| Reviewing quality | [Current open findings](review-response.md#current-open-findings) → `docs/review-findings.md` → `docs/research/wiki-findings.md` → `docs/engineering/refactoring-roadmap.md` → `docs/testing.md` → `CHANGELOG.md` |
| Working on visuals | `docs/ui-guidelines.md` → the relevant spec; review the pictures supplied with the task prompt |

## Current status (2026-12-30)

- **Specs:** `spec-0001` .. `spec-0832` are indexed in the [spec catalog](../spec/README.md).
  Spec 457 defines [batch delivery](../.agents/skills/project-sdd-workflow/SKILL.md#batch-delivery).
  Spec 456 reconciles the guides and [review ledger](review-response.md#current-open-findings).
  Spec 461 implements [ADR-025](adr/adr-025-authoritative-collaborative-generations.md)
  with authoritative persisted cluster CRDT generations and missing-origin
  replay convergence regressions. Spec 462 reports webhook retry persistence
  outcomes explicitly and reconciles uncertain commit acknowledgments. Spec 463
  stores durable membership/account recovery records and reconciles them across
  failed reassignment, session cleanup and restarts. Spec 464 owns immutable
  account submissions, clears completed credential drafts and waits for pending
  account operations during close. Spec 465 adds bounded shared-content range
  reads and releases the server lock before video range reads. Spec 466 adds
  typed recovery outcomes and metrics plus the generation reconstruction
  benchmark matrix. Spec 467 reconciles historical review IDs and automates
  ledger completeness checks. Spec 468 consolidates account operations in one
  controller with localized accessible server-settings pending state. Spec 469
  records bounded media range allocation/seeking measurements, and spec 470
  defines the independent multi-node operational verification plan with
  readiness gates left pending. Spec 471 records passing external
  PostgreSQL/Redis, Docker backup/restore and Android emulator smoke runs.
  Specs 472-473 add production PostgreSQL shared coordination adapters and
  multi-node startup wiring plus the passing independent two-container
  rehearsal and readiness evidence. Spec 474 adds backward-compatible
  PostgreSQL schema v7 content-size metadata and the passing cross-version
  v6→v7 rolling migration rehearsal. Specs 475-484 fix the thirteenth-review
  PostgreSQL findings: transaction-level fencing, consistent snapshots,
  persistent worker generations, database-clock bounded lease acquisition,
  concurrent initialization, explicit subscription resets, durable publication
  identities (schema v8), required integration gates, incremental row writes
  and the distributed-correctness skill/ledger. Specs 485-504 address the
  fourteenth review and its follow-ups: schema v9 legacy publication backfill and runtime
  discovery, schema v10 pending-aware bounded publication identity retention
  (ADR-026), two-phase coherent startup snapshots, same-lease expected-revision
  row locking, post-lock lease/worker database time, deadline-bounded row-lock
  acquisition/connection creation/cleanup, deterministic remote-departure clock
  and pending-reason diagnostics, explicit-cursor subscription reset tests,
  scoped page/block PostgreSQL persistence, an amplification benchmark matrix,
  dynamic rolling-migration labels with legacy/late publication recovery
  rehearsal, extended distributed skills and the fourteenth-review ledger.
  Specs 499-502 add copy-on-write structural page-diff persistence,
  collaboration snapshot hashing (schema v11) and modularized PostgreSQL
  adapters, shared interleaving fixtures, CRDT encoding/hydration and full
  amplification measurements including the release `very_large` matrix, and a
  rolling rehearsal with actively blocked old-schema writes. Specs 503-504 add
  PostgreSQL COPY snapshot staging/server-side row diff, borrowed block JSON
  projections, batched block upserts, a corrected CRDT benchmark fixture and
  delta-only CRDT authoritative replacement. Specs 505-523 address the
  fifteenth review: execution-time ownership expiry and post-commit validation,
  schema v12 publication timestamp default/repair, schema v13 event-insert
  identity trigger, cursor-ahead reset, clustered request benchmark and
  revision-aware coherent projection reuse, schema v14 retention index and
  batched cleanup, COPY staging breakdown, long-lived CRDT measurements,
  subscription error propagation, shared ownership helpers, serialization
  equivalence, process-shaped publication rehearsal, contention matrix, skills,
  study guide and compatibility boundaries. Specs 524-538 address the
  sixteenth review: coherent snapshot+revision projection loads, authoritative
  collaboration generation advancement, candidate-state collaboration
  persistence and recovery/fail-closed isolation, bounded on-publish plus
  independently committed budgeted maintenance cleanup, deadline-bounded
  post-commit ownership validation, equivalent warm/cold/peer-invalidated/
  recovery and incremental/full-state CRDT benchmarks with >=20-sample
  nearest-rank percentiles, and skills/study-guide/ledger updates. Specs 539-554
  address the seventeenth review: worker renewal operation identity (schema
  v15 `renewal_revision`), full-identity conditional cleanup/release preserving
  newer renewals, shared bounded compensation with classified outcomes and
  metrics, token-specific deferred workspace-cleanup recovery with TTL
  fallback, deterministic paged maintenance workspace discovery with
  independent row/workspace/batch/deadline budgets and resumable progress,
  split and tightened deadline tests, retained test-gate logs and
  committed-range whitespace checks, modularized PostgreSQL integration tests,
  a measured server-lock-hold benchmark for worker coordination, skill and
  study-guide lessons, and docs/ledger reconciliation. Follow-up specs 555-558
  close the documented residuals: worker lease coordination moved outside the
  shared server mutex (waiter block 0.00 ms during contended renewal), durable
  schema v16 deferred workspace-cleanup recovery across restart, periodic
  resumable background cluster maintenance without the server lock, and the
  recorded 2026-12-27 Docker rolling rehearsal passed schema 6→16 (PostgreSQL
  16.16, Redis 7.4.12, commit `850af42`, artifact
  `target/rolling-migration/summary.json`); the earlier 2026-12-27 schema 6→14
  rehearsal at `df73755` (`target/review16-77547382/summary.json`) remains
  historical evidence. Specs 559-560 close the live performance residuals:
  PostgreSQL page-marker deltas for alternating-node projections, baseline-aware
  COPY reuse of unchanged block JSON, in-place CRDT generation updates without
  history copy, and rerun small/typical/large clustered and amplification
  matrices. Specs 561-566 close the explicit fallback paths: SQLite
  page-marker deltas, content-aware baseline reuse for reparsed and scoped
  writes, CRDT checkpoint generations with stale-client resets and update
  rejection, harness marker parity with tested fallback, and offline stale-client edit rebasing.
  Current schema is v16.
  Specs 347-455 cover provider-neutral email, password reset,
  shared media/video playback, Web UI, templates, Android native tablet target,
  credential stores, webhook allowlist/events, PostgreSQL pooling/migrations/
  history, crash recovery, scheduled benchmarks, incremental JSON history,
  awareness deltas, snapshot publication/write-coordination decisions,
  Auth/Webhook services, DTO/view-model narrowing, legacy HTTP parser removal,
  documentation reconciliation, complete backup/restore, asynchronous and
  private media staging, typed binary media, benchmark comparison, correlated
  tail-latency measurements, behavioral client/UI boundaries, contextual
  operation errors, documentation/readiness consistency, cluster publication
  and recovery hardening, CRDT generation seeding, pre-auth upload buffering,
  honest local backend resolution, settings localization and the eighth/ninth
  review ledgers, Unicode-safe Yrs reseeding/editing, ordered cluster
  Change/CrdtUpdate replay, WebSocket CRDT capabilities, guarded background
  writers, localized switch accessibility, the tenth-review ledger, remote
  missing-reseed history fallback, deterministic cluster reset identity,
  live socket capability refresh, nested webhook retry lease removal, orphan
  auth account recovery and the eleventh-review ledger.
  `spec-016` remains a tracking plan with B3 blocked and the other tracks
  complete. The earlier passes cover
  personal/account/workspace/people settings, spellchecking, localization
  formats, calendar/mobile browser preferences, browser push, Resend digests
  and page updates, workspace import, desktop navigation/covers/controls,
  sidebar presets, AI provider discovery/progress, ordered persistence and
  recovery (specs 222-290), lazy history snapshots, incremental SQLite history
  versions and the consolidated review ledger.
- **Tests:** the core suite (`cargo test --no-default-features --all-targets`),
  targeted desktop checks, clippy and `tests/docs.rs` are the current gates;
  specs 347-379 add dedicated email, token, media, template, pagination,
  local-sharing, Android, credential-store, webhook, pool/migration,
  crash-recovery, benchmark, snapshot/write-benchmark and event-boundary
  tests. Opt-in Docker backup/restore and PG/Redis adapter jobs run in CI.
- **Runtime:** in-process server plus Axum HTTP/WebSocket adapter; `--database`
  selects SQLite with Argon2id accounts, sessions, normalized pages/blocks and
  incremental `collab_versions` history rows. Optional PostgreSQL and Redis
  adapters sit behind features. The desktop connects remotely with
  `--server`/`--token` or Settings → Server and remembers the session token
  through the OS credential store (Windows Credential Manager, macOS Keychain,
  Linux/BSD Secret Service) with a private-file fallback.
- **Android:** native eframe/egui NativeActivity tablet target (landscape,
  desktop layout; phone adaptation deferred) is **Build verified** and
  **Runtime verified** on the `Samsung_Galaxy_Tab_A11_Plus` AVD for launch,
  first frame, touch/keyboard editing, lifecycle/resume, restart persistence,
  density/rotation changes and sign-in plus peer-edit reconnection after a
  server restart (evidence in `target/android/review6-evidence/`). Spec 0675
  verified the physical SM-X230 smoke, and spec 0679 completed physical IME
  preedit/commit/rotation, keyboard insets, background/force-stop flush,
  offline retry and merge, history restore, Markdown/CSV export and complete
  backup/restore evidence under `target/android/physical/`. Spec 0680 added the
  AccessKit Android accessibility bridge and verified TalkBack semantics and
  actions on the same tablet (named page/sidebar/block/status/button/settings
  nodes; page switch, settings/share dialogs, to-do toggle and block focus with
  soft keyboard); spec 0695 repeated the validation with the APK extracted from
  the verified distribution archive. Spec 0696 fixed a REST snapshot reseed
  ordering defect exposed by the final remote-merge gate, stabilized the
  headless remote CRDT tests, and rebuilt/revalidated the package and physical
  TalkBack evidence from the clean final source. R21 findings 0697–0705 fixed
  atomic idempotency outcomes, revision-safe MLS reconciliation, consistent
  post-recovery catalogs, multi-range CRDT reconciliation, bounded receipt
  retention, incremental issue lifecycle and recoverable package publication;
  roadmap 0706–0712 added conformance/recovery/benchmark/operational evidence.
  R23 findings 0724–0730 fixed async durable acknowledgements, accessible
  conflict confirmation and rich-text preservation, anchor-preserving CRDT
  diff fallback, typed committed-without-response reconciliation and journaled
  fallback package publication. Only the independent cryptographic audit
  remains a release blocker. See `docs/operations/android-build.md` and the
  [Android release readiness matrix](operations/android-release-readiness.md).
- **Deployment:** `ion-of-notes-server` builds without the desktop stack;
  `Dockerfile`, `compose.yml`, `compose.prod.yml` (Caddy TLS) and the optional
  email/browser-push configuration run it with the `ion-data` volume, loopback
  binding, read-only root, dropped capabilities and `/health`/`/ready`/
  `/metrics`. See `docs/operations/deployment.md`.
- **Collaboration:** members, groups, shares, sync log and page snapshots
  persist in `collab.json` or SQLite. `/ws/workspace/{id}` uses single-use
  tickets and streams changes with presence and resume; Yrs CRDT merges page
  title, block text, block structure, page properties and database row
  registers, with desktop awareness cursors. Email notifications and browser
  push are optional and access-checked.
- **Multi-node:** the ADR-023 coordination foundation (specs 401-408) provides
  deployment-mode validation, workspace revision leases, shared content storage,
  clustered event distribution, fenced worker ownership and cross-node
  session/access invalidation, verified by a two-node HTTP/WebSocket harness.
  [ADR-024](adr/adr-024-authoritative-mutation-and-delivery.md) defines durable
  document mutation acceptance and the distributed delivery contract.
  Production PostgreSQL shared adapters and startup wiring (spec 472) are
  **Runtime verified** and **Operationally verified** by the independent
  two-container rehearsal in `scripts/powershell/smoke-multi-node.ps1` (spec 473), the
  rolling migration rehearsal in `scripts/powershell/smoke-rolling-migration.ps1`
  (specs 474, 496, 501, 538, 556, 557; schema 6→16 recorded 2026-12-27 on
  commit `850af42`, with legacy/late publication recovery, mixed-version
  writes/media/CRDT, blocked old-schema write rollback during replacement and
  old-image schema guard), the thirteenth/fifteenth/sixteenth-review fencing,
  snapshot, deadline, retention, history hash, modularization, projection,
  recovery and scoped-write fixes, and the seventeenth-review schema v15/v16
  renewal identity, durable/deferred cleanup, periodic maintenance budgets,
  outside-mutex worker coordination, split deadline checks, gate diagnostics,
  page-delta projection loading for PostgreSQL, SQLite and the harness,
  content-aware baseline block reuse across full/scoped/SQLite writes, in-place
  CRDT updates with checkpoint generation/reset protocol and offline edit
  rebasing, plus server-lock measurement with PostgreSQL regression/benchmark
  tests (specs 475-566). Current schema v16 is PostgreSQL
  integration and Docker rolling rehearsal verified. See [multi-node operations](operations/multi-node.md).
- **Desktop recovery:** explicit temporary workspace mode, recovery-copy export,
  ordered background catalog and workspace operations, delayed/stopped-worker
  recovery views, explicit session ownership and the separated `ui/transition`
  coordinator/presentation modules (specs 260-290).
- **Clean room:** strict public-behavior-only observation. No capture, proxy,
  Wireshark, source maps or decompilation. B3 is blocked; **B4 public docs were
  reviewed on 2026-11-08** (`docs/research/public-api-analysis.md`). B5 is done.
- **Localization:** English, Brazilian Portuguese and Esperanto; the i18n
  suite enforces locale keys for desktop `ui_text` literals and dynamic
  plural/parameter messages.
- **Visual review:** reference pictures are supplied with the task prompt and
  reviewed there; compare UI changes against them using `--screenshot`.

## Directory layout

- [Architecture decisions](adr/) keeps the ADR series together.
- [Operations](operations/) covers deployment, recovery drills and Android releases.
- [Security](security/) covers authorization, encryption and persistence safeguards.
- [Research](research/) preserves clean-room observations and design research.
- [Engineering](engineering/) covers benchmarking and maintenance roadmaps.
- The documentation root holds the core contracts, contributor guides and review records.

## Documentation map

```mermaid
flowchart TD
    README[README.md] --> INDEX[docs/index.md]
    INDEX --> STUDY[docs/technical-study-guide.md]
    INDEX --> ARCH[docs/architecture.md]
    INDEX --> GUIDE[docs/contributor-guide.md]
    INDEX --> UIGUIDE[docs/ui-guidelines.md]
    INDEX --> SEC[docs/security/security-hardening.md]
    INDEX --> AUTHZ[docs/security/authorization.md]
    INDEX --> PERSIST[docs/security/persistence-integrity.md]
    INDEX --> PERF[docs/engineering/performance-roadmap.md]
    INDEX --> REVIEWRESP[docs/review-response.md]
    INDEX --> REFACTOR[docs/engineering/refactoring-roadmap.md]
    INDEX --> TEST[docs/testing.md]
    INDEX --> GLOSS[docs/glossary.md]
    INDEX --> REVIEW[docs/review-findings.md]
    INDEX --> WIKI[docs/research/wiki-findings.md]
    INDEX --> API[docs/api-contract.md]
    INDEX --> PUBLIC[docs/research/public-api-analysis.md]
    API --> PUBLIC
    INDEX --> CLEAN[docs/research/clean-room.md]
    INDEX --> REQ[docs/requirements.md]
    INDEX --> DATA[docs/data-model.md]
    INDEX --> UNK[docs/research/unknowns.md]
    INDEX --> DEPLOY[docs/operations/deployment.md]
    INDEX --> ADR[docs/adr-*.md]
    INDEX --> SPECS[spec/README.md]
    AGENTS[AGENTS.md] --> INDEX
    SPECS --> ARCH
    REVIEW --> SPECS
    WIKI --> ARCH
```

## Document catalog

| Document | Audience | What it is the source of truth for |
| -------- | -------- | ---------------------------------- |
| `AGENTS.md` | agents, contributors | Working rules, architecture guidelines, module tree, commands, conventions, commit rules |
| `README.md` | everyone | Project overview, quick start, feature/status summary |
| `docs/index.md` | everyone | Reading order and documentation map |
| `docs/architecture.md` | contributors, agents | System context, layers, modules, request/persistence flows, diagrams |
| `docs/technical-study-guide.md` | developers studying the codebase | Didactic map of Rust, architecture, CRDT, realtime, persistence, egui and text-anchor concepts with reading paths and exercises |
| `docs/operations/deployment.md` | operators | Container deployment, TLS/reverse proxy, backups, secrets, upgrades and hardening |
| `docs/operations/dogfooding.md` | users, maintainers | Single-node trial setup, complete backup/restore/export drill, conlang workspace and weekly triage |
| `docs/contributor-guide.md` | contributors, agents | Step-by-step SDD/TDD workflow and how to add features |
| `docs/ui-guidelines.md` | UI contributors, agents | Alignment, margins, padding, design constants and how to add new UI tokens |
| `docs/security/security-hardening.md` | operators, contributors | Auth boundary, owner password, login limits, sessions, request bounds and webhook egress |
| `docs/security/e2ee.md` | operators, contributors | E2EE threat model, modes, MLS/HPKE protocol decision and reduced-trust web warning |
| [R18 verification](review-response.md#r18-verification-and-release-decision) | operators, contributors | Finding dispositions, drills and remaining production evidence |
| `docs/security/authorization.md` | server contributors | Roles, capabilities, page access resolution and nested-resource gaps |
| `docs/security/persistence-integrity.md` | operators, contributors | Atomic snapshots, failure reload, JSON limits and backup/restore |
| `docs/engineering/performance-roadmap.md` | contributors | Deferred performance/scale work and the measurement plan |
| `docs/engineering/performance-improvements.md` | contributors | 2026-11-12 performance pass: what changed and what is staged |
| `docs/review-response.md` | reviewers, maintainers | Consolidated findings ledger and finding → response → spec/evidence/commit map across all review rounds |
| `docs/engineering/refactoring-roadmap.md` | contributors | Implemented general refactors and the risk-ordered deferred work |
| `docs/testing.md` | contributors, agents | Test strategy, test crates, fakes, red/green discipline |
| `docs/glossary.md` | everyone | Shared vocabulary (domain, ports, adapters, DTOs, CRDT, clean room, …) |
| `docs/review-findings.md` | maintainers, reviewers | Findings from the architecture/performance review and their resolution |
| `docs/research/wiki-findings.md` | maintainers, reviewers | DeepWiki source/commit, page map, adopted findings and stale-claim reconciliation |
| `docs/requirements.md` | everyone | Functional and non-functional requirements, requirement → spec map |
| `docs/backlog.md` | maintainers, agents | Ordered work that is planned but not started; each item becomes a spec |
| `docs/security/upload-security.md` | maintainers, reviewers | Custom emoji/upload/paste threat model and dependency gate |
| `docs/data-model.md` | contributors, agents | Entities, fields, relationships, invariants, persistence shape |
| `docs/api-contract.md` | client/server contributors | In-process and Axum routes, legacy and v2 DTOs, capabilities and status codes |
| [`sdk/README.md`](../sdk/README.md) | integrators | Zero-dependency TypeScript/Python clients, scoped tokens and n8n workflow |
| `docs/research/api-observations.md` | clean-room researchers | UI/public evidence inventory and unknown server behavior |
| `docs/research/public-api-analysis.md` | architects, API contributors | B4 public Notion API analysis, comparison and roadmap |
| `docs/research/clean-room.md` | everyone | Allowed sources, observation levels, stop conditions, Wireshark guidance |
| `docs/research/reverse-engineering-log.md` | reviewers, agents | Auditable clean-room log of observations vs inferences |
| `docs/research/unknowns.md` | everyone | Open reconstruction questions and their status |
| `docs/security/security-assurance.md` | maintainers, operators | Security/privacy assurance register and release gate evidence |
| `docs/research/research-spellcheck-and-email.md` | contributors | Spellcheck engine and Resend research notes and follow-ups |
| [android-build.md](operations/android-build.md) | contributors | Build the NativeActivity tablet target and run emulator checks |
| [android-release-readiness.md](operations/android-release-readiness.md) | contributors | Separate emulator evidence from physical-device and IME checks |
| [multi-node.md](operations/multi-node.md) | contributors | Coordination harness, deployment prerequisites and convergence limitations |
| [graphify.md](engineering/graphify.md) | contributors | Repository graph setup and freshness checks |
| `docs/adr/adr-001..033` | maintainers | Accepted architecture, API, modularization, clean-room, storage, transport, icon, desktop-lifecycle, Web UI, media, Android, multi-node, collaborative-generation, publication-identity-retention, [extension-model](adr/adr-027-extension-model.md) [deferred large changes](adr/adr-028-deferred-large-architecture-changes.md) and [E2EE protocol](adr/adr-029-e2ee-protocol.md) and [E2EE final architecture](adr/adr-030-e2ee-final-architecture.md) and [storage-ports evaluation](adr/adr-031-storage-ports-evaluation.md) and [native-first clients](adr/adr-032-native-first-clients.md) and [operational capacity without commercial plans](adr/adr-033-operational-capacity-without-commercial-plans.md) decisions |
| `docs/engineering/benchmarking.md` | maintainers, reviewers | Reproducible local and cross-application benchmark protocol and artifact requirements |
| `scripts/README.md` | contributors, agents | Reusable checks, smoke tests, packaging and backup scripts |
| [`operations/packaging.md`](operations/packaging.md) | contributors, release managers | Linux, Android and Windows client+server packaging |
| `spec/README.md` | everyone | Spec index, status, and the SDD lifecycle |
| `CHANGELOG.md` | everyone | What changed, in what spec, with verification notes |

## Source-of-truth rules

1. **Behavior requirements** live in `docs/requirements.md`; a spec records the
   slice that implements them.
2. **Data shape** lives in `docs/data-model.md`; Rust structs are the executable
   form.
3. **Architecture decisions** live in ADRs; `AGENTS.md` summarizes the standing
   guidelines.
4. **The current API** is `docs/api-contract.md`; the original service's
   contract is unknown and must not be inferred from our implementation.
5. **UI layout and design constants** are `docs/ui-guidelines.md`; the
   executable values are in `src/ui/constants.rs`.
6. **Visual evidence** comes from the reference pictures supplied with the
   task prompt; the review happens in the prompt.
7. **Clean-room evidence** is `docs/research/api-observations.md` and
   `docs/research/reverse-engineering-log.md`; no capture is authorized under B1.
8. **Public API evidence** is `docs/research/public-api-analysis.md` plus the
   **Observed (public docs)** rows in `docs/research/api-observations.md`. It describes
   the public integration contract, not the original private server.

## Keeping docs current

- Behavior change → update requirements + the relevant spec.
- New entity/field → update data model.
- New route/DTO/status → update `docs/api-contract.md`.
- New module or dependency direction change → update `AGENTS.md` and
  `docs/architecture.md`.
- UI layout, alignment, spacing or design-token change → update
  `docs/ui-guidelines.md` and the relevant spec.
- Completed spec → update `CHANGELOG.md`, `spec/README.md`, and commit.

## Recent changes and outstanding work

See the [specification index](../spec/README.md) for implementation status and
the [R30 disposition](review-response.md#r30-disposition) plus
[current open findings](review-response.md#current-open-findings) for current
residual risks. The R30 review (specs 0776-0794) closes destructive reorder,
three-way confirmation reconciliation, rejected-snapshot retry, page PATCH
edit tokens and confirmation-read retry, duplicate-after-typing ordering,
logical reversal slots, protected unknown comment outcomes and progress budgets,
restore marker recomposition, typed comment errors, v2 editor writes, shared
confirmation control, admission/worker/recovery persistence modules, expanded
transactional conformance, a 4x4 failure matrix, corrected release/revision
benchmarks, real Restic and external PostgreSQL/Redis smoke evidence; physical
Android, Windows-native, independent crypto audit and full external recovery
rehearsals remain residual checks. Specs 485-558 cover schema v9-v16 publication
identity recovery/retention, timestamps, triggers, indexes, revision markers
and collaboration snapshot hashing; ownership expiry after delayed writes;
coherent startup; same-lease fencing; scoped/structural/COPY persistence; CRDT
delta replacement and long-lived measurements; cursor-ahead recovery; clustered
request benchmarks and projection reuse; coherent projection snapshot
provenance, collaboration generation advancement, candidate-state isolation
and mandatory recovery; bounded and independently committed retention cleanup;
deadline-bounded post-commit validation; equivalent benchmark workloads;
worker renewal operation identity (schema v15), bounded/deferred ownership
cleanup, paged/budgeted maintenance discovery, split deadline tests, retained
gate logs, committed-range whitespace checks, modularized PostgreSQL tests,
measured server-lock hold and review/documentation/skill ledgers, followed by
specs 555-558 (outside-mutex worker coordination, schema v16 durable deferred
cleanup, periodic resumable background maintenance and schema 6→16 Docker
rolling rehearsal), followed by specs 559-560 closing alternating-node
projection deltas, full-scope baseline COPY serialization reuse, in-place CRDT
generation updates and larger benchmark reruns, and specs 561-563 closing the
SQLite page-marker, reparsed-block baseline and CRDT checkpoint/reset fallback
paths; specs 564-566 close scoped-write serialization reuse, harness marker
parity/fallback coverage and stale-client offline text rebasing. Explicit
residuals remain in
[current open findings](review-response.md#current-open-findings): physical
Android device checks and documented external-adapter/new-block/non-text
boundaries.
