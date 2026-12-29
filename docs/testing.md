# Testing guide — ion-of-notes

**Interpreting the gates.** Run `cargo test --locked --all-targets` and
`cargo test --locked --test docs`. A passing suite covers the checked-in
scenarios. [Review 12](review-response.md#twelfth-review) used temporary
probes outside that suite. [Review 14](review-response.md#fourteenth-comprehensive-review-r14-01-through-r14-12)
used temporary probes then added real-adapter and deterministic regressions.
For mixed REST/CRDT changes, vary which peer opens first, replay immediately
and after a delay, then check an old client and reload the next peer edit from
the store. For manual webhook retries, compare the HTTP result with the stored
schedule after an injected failure. Remote departure and PostgreSQL
subscription tests use explicit clocks/cursors and SQL locks rather than
sleep/thread-speed assumptions.

This document explains the test strategy, the test-crate layout, the shared
fixtures, and the red → green → refactor discipline. It is the practical
companion to `AGENTS.md` (TDD rules) and `docs/contributor-guide.md` (the
workflow).

## 1. Principles

1. **No production code without a failing test first.** For a pure move or
   rename, the red step is a compile failure caused by the new module
   declaration before the code is moved.
2. **Tests use public interfaces only.** A test imports `ion_of_notes::…`; it
   never reaches into a private function.
3. **Tests never live in `src/`.** No `#[cfg(test)]` block is allowed there.
4. **One integration-test crate per module**, named after the module
   (`tests/model.rs`, `tests/server.rs`, …).
5. **Shared helpers live once** in `tests/common/mod.rs` (DRY).
6. **Determinism:** unique temporary paths, no wall-clock assertions, no
   listener left running, no network dependency, no test-order dependency.

## 2. Test pyramid in this project

The project is a desktop app with a clean domain, so the pyramid is weighted
towards fast integration tests around the seams rather than a separate unit
test suite.

```mermaid
flowchart TD
    E2E["End-to-end scenario<br/>tests/integration.rs"]
    ADP["Adapter tests<br/>server, client, store, collab_store"]
    PURE["Pure domain and helper tests<br/>model, collab, ui, shortcuts, templates, i18n"]
    VIS["Visual checks<br/>--screenshot and reference pictures"]
    E2E --> ADP --> PURE
    VIS -. manual confirmation .-> E2E
```

| Level | What it proves | Cost |
| ----- | -------------- | ---- |
| Pure tests | rules, ranking, diff, filters, parsing, formatting | milliseconds |
| Adapter tests | routes, envelopes, persistence, HTTP parsing, concurrency | milliseconds |
| End-to-end | client + server + store work together | milliseconds |
| Visual checks | headless layout/interaction matrix plus opt-in screenshot comparison | seconds, manual comparison |

## 3. Test-crate map (854 default-feature tests, 612 core, 2026-12-27)

| File | Tests | Covers |
| ---- | ----: | ------ |
| `tests/model.rs` | 48 | entities, tree, search, diff, index, settings, catalog, comments, view indices, invariant fuzz, JSON round-trip, reaction round-trip, legacy icon migration, subpage runs, trash/restore, page moves, image assets, blank-page content |
| `tests/server.rs` | 15 | routes, envelopes, status codes, HTTP parse/format, malformed framing, concurrent loopback, subpage markers |
| `tests/collab.rs` | 17 | members, shares, access resolution, sync log, versions, lazy snapshots, encoding errors, export, realtime contract |
| `tests/authorization.rs` | 9 | direct and nested page shares, workspace/search/sync projections, CRDT and webhook scope |
| `tests/moves.rs` | 4 | destination-page checks for database moves, upload creator/page access, delete-event visibility |
| `tests/security.rs` | 9 | auth boundary, owner token, login budgets, password resolution, session growth |
| `tests/ui.rs` | 151 | palette, block menu, status colors, commit plan, debounce, invite parsing, Library filters/Trash/context menu, peek modes, page header actions, sidebar icons/tabs/presets, comments/reactions, settings matcher/row filtering, search cache, frame mutation gate, cursor index, caret geometry, inline threads, catalog normalization, select-all/formatting/shortcuts, undo/redo, design tokens, visual/accessibility policy, picker/emoji/categories, custom artwork, local saves, recovery and workspace transitions, delayed/stopped workers, imports and reconciliation |
| `tests/client.rs` | 16 | typed client methods, local/remote v2 auth, v1/v2 error mapping, retry policy, encode/decode failures |
| `tests/contract.rs` | 20 | v2 versioning, structured errors, auth, capabilities, request IDs, HTTP headers |
| `tests/routes.rs` | 5 | declarative route policy: capability, owner-only, page-scoped, block limit |
| `tests/pagination.rs` | 12 | list envelopes, page windows, cursors, page bounds, v2 pages/search/sync/versions |
| `tests/blocks.rs` | 12 | rich text, block metadata, nesting, tables, unsupported types, block endpoints |
| `tests/properties.rs` | 9 | property schemas/values, clear rules, row migration, databases/data sources, property items |
| `tests/views.rs` | 10 | view CRUD, filters/sorts, board/calendar grouping, query pagination |
| `tests/comments.rs` | 16 | comment CRUD/pagination, anchors, local tokenless comments, attachments, users, file uploads, binary upload client |
| `tests/webhooks.rs` | 16 | subscriptions, verification, signatures, outbox/worker, delivery/retry, dead letter/requeue |
| `tests/shared_limits.rs` | 3 | SQLite shared workspace budget, window reset and four-connection contention |
| `tests/web.rs` | 19 | Axum adapter, request IDs, Retry-After, body limits, query strings, webhooks, projections, `/ready`, `/metrics` |
| `tests/realtime.rs` | 10 | WebSocket auth, ready/backlog/resync, live change, presence, awareness, ping, message budget |
| `tests/crdt.rs` | 17 | Yrs convergence, structure/property/row registers, server projection, WebSocket CRDT sync, delta authoritative replacement and convergence, checkpoint generation resets and stale-update rejection |
| `tests/ui_crdt.rs` | 10 | client Yrs diff, structure/property/row planning, empty-sync baseline, projection, convergence, checkpoint reset offline edit rebasing |
| `tests/remote.rs` | 32 | login, remote REST/CRUD/CRDT and WebSocket change/awareness, pending awareness, remembered session privacy, platform ACL/permission, held writes and reconnects, explicit departure clock near/past deadline, repeated close/disconnect, pending reason diagnostics |
| `tests/auth.rs` | 15 | Argon2id, login, logout, demo token, sessions, SQLite restart, password-file secret, invitations, password change/reset |
| `tests/sqlite_store.rs` | 17 | workspace/collab round-trip, page/block writes, block migration, incremental history versions and legacy migration, accounts/sessions, JSON migration, SQLite page-marker projection deltas |
| `tests/limits.rs` | 14 | rate/workspace budgets, size/block boundaries, block limit, 409/503/529, Retry-After |
| `tests/shortcuts.rs` | 9 | shortcut table, exactness, focus/modifier guard |
| `tests/ollama.rs` | 14 | endpoint parsing, shared provider transport, request/response decoding, chunked bodies, status |
| `tests/collab_store.rs` | 7 | collaboration JSON round-trip, missing-file seed, corrupt-file preservation, restart restore, failing store |
| `tests/fidelity.rs` | 6 | chrome colors, strong font, tab truncation, seeded page shape |
| `tests/store_port.rs` | 5 | injectable store, failing store → `500`, null store |
| `tests/store.rs` | 5 | JSON save/load, atomic write, missing file seed, workspace catalog |
| `tests/cli.rs` | 5 | argument parsing for desktop, screenshot and serve |
| `tests/templates.rs` | 3 | template catalog, stable page building, purpose mapping |
| `tests/app.rs` | 14 | composition root wiring, replace-workspace, catalog publication/retry, session ownership, restart/recovery, core-without-desktop feature seam |
| `tests/i18n.rs` | 5 | key completeness across locales, fallback, desktop literal coverage, dynamic plural/parameter messages |
| `tests/deployment.rs` | 15 | Dockerfile, Compose hardening, Caddy TLS, build profiles, toolchain pins, release workflow matrix, multi-node/rolling rehearsal script and required external gate wiring |
| `tests/perf.rs` | 4 | opt-in load/serialize/search/CRDT, snapshot/retention, real save-path history, long-lived CRDT workload matrix |
| `tests/load.rs` | 1 | opt-in 8-thread read/write p50/p95 under the workspace lock |
| `tests/docs.rs` | 1 | relative links, table columns and Mermaid fences |
| `tests/spelling.rs` | 4 | Spellbook/Hunspell dictionary parsing and suggestions (desktop) |
| `tests/calendar.rs` | 1 | configurable calendar week start (desktop) |
| `tests/workspace_import.rs` | 4 | markdown/text/CSV/HTML/PDF/DOCX/EPUB/ZIP import hierarchy (desktop) |
| `tests/visual_matrix.rs` | 6 | headless layout, locale/scale, overlay resize, Escape focus, save failure and deep-tree regressions |
| `tests/postgres_store.rs` | opt-in | PostgreSQL workspace/collab/auth round-trip |
| `tests/redis_limits.rs` | opt-in | Redis fixed-window shared limit and health |
| `tests/multi_node_postgres/` | opt-in (53) | PostgreSQL fencing, snapshots, worker generations and schema v15 renewal operation identity, delayed/conditional cleanup and overlapping renewals, bounded compensation and durable schema v16 deferred workspace-cleanup recovery across restart, post-lock lease/worker time, row-lock deadlines, concurrent init, deterministic subscription reset, legacy/retained publication recovery, old-writer timestamp/trigger identity retention, proactive sweep, retention index/batched cleanup and paged/budgeted resumable maintenance slices, page-marker projection deltas, baseline shared/reparsed/scoped block COPY reuse, scoped/structural page persistence, COPY bulk snapshot staging/server-side diff, delayed ownership write lifetime, schema v6→v16 compatibility, collaboration history hashing, serialization equivalence and mixed-version rehearsal |
| `tests/postgres_perf.rs` | opt-in benchmark (3) | PostgreSQL amplification matrix (small/typical/large/very_large/collab_heavy): scoped page/block, structural page create, full replace, snapshot read; WAL, DB growth, heap blocks, scans, row counts, allocator bytes, latency, fixture seed timing; corrected CRDT encode/decode and hydration matrix; complete clustered REST/read/CRDT request-path matrix |
| `tests/smoke.rs` | 2 | real listener: operational endpoints, authenticated v2 workspace and email worker |
| `tests/screenshot.rs` | 3 | `ColorImage` → RGBA, PNG output |
| `tests/integration.rs` | 1 | client → server → store end to end |
| `tests/architecture.rs` | 5 | layer direction, shared widgets, catalog seam, store errors and transition separation |

Run the two feature passes:

```sh
# 604 core tests: no eframe/egui/wgpu, no binary and no UI test crates
cargo test --all-targets --no-default-features

# 190 desktop UI tests: the four UI crates, with the default-on desktop feature
cargo test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot

cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo fmt --check

# Or run the full gate, including the Markdown and committed-range whitespace checks:
pwsh -File scripts/powershell/quality.ps1
pwsh -File scripts/powershell/check-whitespace.ps1

# PowerShell-free equivalent (docs checks are in tests/docs.rs):
sh scripts/bash/quality.sh

# Failed test-gate output is always retained:
Get-Content target/gate-logs/test-core.log
Get-Content target/gate-logs/test-desktop.log

# Full default-feature suite: 845 tests including visual_matrix and
# desktop-gated tests
cargo test --all-targets

# Optional external stores:
cargo check --no-default-features --features postgres,redis
# Starts disposable PostgreSQL/Redis containers, runs the opt-in adapter
# tests and removes the containers again (needs Docker):
pwsh -File scripts/powershell/smoke-external.ps1
ION_OF_NOTES_POSTGRES_TEST_URL=... ION_OF_NOTES_REDIS_TEST_URL=... \
ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1 ION_OF_NOTES_REQUIRE_REDIS_TESTS=1 \
  cargo test --no-default-features --features postgres,redis \
  --test postgres_store --test redis_limits --test multi_node_postgres \
  -- --test-threads=1
# Without the URLs tests print explicit SKIPPED lines; with the REQUIRE flags
# a missing URL fails instead of silently returning.
# Opt-in PostgreSQL amplification matrix (disposable database):
ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=... \
ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1 \
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=small,typical,large \
  cargo test --locked --no-default-features --features postgres \
  --test postgres_perf -- --nocapture --test-threads=1
# Opt-in server-lock hold during worker coordination (worker_lock scenario):
$env:ION_OF_NOTES_POSTGRES_PERF = '1'
$env:ION_OF_NOTES_POSTGRES_PERF_SCENARIOS = 'worker_lock'
cargo test --locked --no-default-features --features postgres --test postgres_perf postgres_server_lock_hold_during_worker_coordination -- --nocapture --test-threads=1
# Independent two-node container rehearsal: PostgreSQL + Redis + shared content
# volume, auth/pages/CRDT/media, backup/restore, outages, rolling replacement:
pwsh -File scripts/powershell/smoke-multi-node.ps1
# Cross-version rolling migration rehearsal (builds previous git revision image
# + current image; derives schema versions/labels from source; Docker required):
pwsh -File scripts/powershell/smoke-rolling-migration.ps1
# Linux + Android physical server-node rehearsal (Docker PostgreSQL/Redis,
# connected unlocked ADB tablet, adb reverse/forward, outage/recovery):
bash scripts/bash/smoke-android-node.sh --serial <serial> --profile debug
pwsh -File scripts/powershell/smoke-android-node.ps1 -Serial <serial> -Profile debug
```

The Linux + Android server-node rehearsal
(`scripts/bash/smoke-android-node.sh` / `scripts/powershell/smoke-android-node.ps1`)
passed on 2026-12-29 with a Galaxy Tab A11+ Wi-Fi (`SM-X230`, Android 17/API
37) and a Linux node over disposable PostgreSQL/Redis (spec 0677): cross-node
auth/pages/CRDT/media, PostgreSQL content rows, and Linux-offline/Android-
offline recovery all passed with `target/android-node/summary.json`.

Operational smoke results recorded 2026-12-21: external PostgreSQL/Redis smoke
passed (spec 471), the Docker backup/restore rehearsal passed, the Android
tablet emulator smoke captured runtime evidence, and the independent two-node
container rehearsal in `scripts/powershell/smoke-multi-node.ps1` passed with startup
rejections, cross-node auth/pages/CRDT/media, two backups/restores, Redis and
PostgreSQL outage recovery, malformed-event reset and rolling replacement
(specs 472-473). The rolling migration rehearsal in
`scripts/powershell/smoke-rolling-migration.ps1` last recorded passed (2026-12-27, commit
`df73755`, specs 474/496/501/538; PostgreSQL 16.16, Redis 7.4.12, artifact
`target/review16-77547382/summary.json`) with two v6 nodes migrated one at a
time through schema 6→16, mixed-version writes/CRDT/media, retained and
post-migration legacy publication recovery, an old-schema write actively
blocked on a row lock and rolled back while its node was replaced, and the
old-image schema guard (`database schema version 16 is newer than supported
version 6`). Schema 12-16 migration shapes/triggers/indexes/tables, contention
matrix, projection provenance/recovery, post-commit ownership deadline and
durable deferred-cleanup restart regressions are also integration verified.
Current schema v16 adds durable deferred ownership cleanup and periodic
resumable background maintenance; PostgreSQL and SQLite page-marker projection
deltas, content-aware baseline block reuse across full/scoped writes, CRDT
checkpoint generation resets and offline stale-client edit rebasing are
integration/benchmark verified. It is verified by the required
PostgreSQL suite (53 scenarios), the `web` scheduler regression and the opt-in
`worker_lock`/larger clustered/amplification benchmarks. The
recorded Docker rolling rehearsal passed schema 6→16 on
2026-12-27 at commit `850af42` (PostgreSQL 16.16, Redis 7.4.12, artifact
`target/rolling-migration/summary.json`). Physical Android device, IME and
accessibility checks remain pending; residual scope is in
[current open findings](review-response.md#current-open-findings).

`cargo test --all-targets` runs the full default-feature suite with the
`desktop` feature, but it links the window into every test binary. Prefer the
two passes above; they are the gate used by `scripts/powershell/check-tests.ps1`
(spec-048), covering the core tests without the desktop stack plus the four
desktop UI crates (with `tests/visual_matrix.rs` and the other desktop-gated
tests run by the full pass). `check-tests.ps1` keeps complete per-pass output
under `target/gate-logs/`, prints it on failure, and `scripts/powershell/quality.ps1` /
`scripts/bash/quality.sh` and CI run `scripts/powershell/check-whitespace.ps1` (or the
equivalent shell check) over the committed range from the merge base so
trailing whitespace cannot hide in an already-committed change (spec 549).

The Rust and PowerShell Markdown checks skip the project-local `.cargo`
directory used by GitLab to cache downloaded dependencies.

### 3.1 Build profile and feature seam

- `desktop` is a default-on cargo feature; `eframe`, `egui`, `image`, `ui` and
  `screenshot` are absent under `--no-default-features`.
- The binary and `tests/ui.rs`, `tests/fidelity.rs`, `tests/ui_crdt.rs` and
  `tests/screenshot.rs` declare `required-features = ["desktop"]`, so the core
  pass skips them.
- `[profile.test] debug = 0` removes full debug info (the old 220-270 MB PDBs);
  the remaining per-test PDBs are about 4-15 MB.
- `[profile.dev] debug = "line-tables-only"` keeps file/line backtraces for the
  app while shrinking its PDB.
- Incremental compilation stays enabled and Cargo keeps its default job count;
  the gate does not set `-j` or `CARGO_INCREMENTAL`.

### 3.2 Runtime smoke tests

The Rust suite does not start the shipped binary or build Docker images.
`cargo test --test smoke` is the no-Docker listener smoke and runs in the normal
test passes. Run the artifact smokes when startup wiring, the listener,
`Dockerfile`, `compose.yml` or the headless binary changes (spec-067):

```sh
cargo test --test smoke                 # real listener, health/ready/metrics/v2
pwsh -File scripts/powershell/smoke-server.ps1     # headless binary + temp SQLite + page
pwsh -File scripts/powershell/smoke-docker.ps1     # opt-in Compose build + volume restart
```

`smoke-server.ps1` builds the release server binary unless `-SkipBuild` is
passed, uses a free loopback port and a temporary database, and always stops
the process. `smoke-docker.ps1` exits cleanly when Docker is unavailable and
uses an isolated `ion-of-notes-smoke-data` volume, so it never touches the
normal `ion-data` volume. The Docker smoke checks `/health`, `/ready`,
`/metrics`, the v2 workspace, a page write/read and persistence across
`--force-recreate`.

Manual container checks remain useful for TLS and multi-arch:

```sh
ION_OF_NOTES_OWNER_PASSWORD=test docker compose config
ION_OF_NOTES_DOMAIN=notes.example.com docker compose -f compose.prod.yml config
docker buildx bake --print
```

`docker compose up --build` must become healthy on `/health`; create
`secrets/owner_password.txt` from the example first. The hardened stack must
show `127.0.0.1:8787:8787`, `read_only: true`, `cap_drop: [ALL]`,
`no-new-privileges` and the `owner_password` secret in `docker compose config`.
For the production manifest, `compose.prod.yml` must show Caddy on 80/443 and
no host port on the app; the `--profile backup` config must include the backup
service. See `docs/operations/deployment.md` for backups, TLS and upgrade checks.

### 3.3 Supply-chain checks

The toolchain and CI inputs are pinned (spec-053):

- `rust-toolchain.toml` selects Rust `1.100.1` with `rustfmt` and `clippy`.
- GitHub Actions are referenced by commit SHA with a version comment; Docker
  and GitLab base images are referenced by digest.
- `renovate.json` groups Cargo, GitHub Actions and Docker updates.
- Both CI systems run Cargo Audit (`cargo audit --deny warnings` in GitLab;
  `rustsec/audit-check` in GitHub). Locally:

```sh
cargo install cargo-audit --version 0.23.0   # once; or use the release binary
cargo audit --deny warnings
```

Vulnerabilities and advisory warnings both fail the GitLab audit.
`.cargo/audit.toml` holds documented temporary exceptions for informational
unmaintained crates only:
`RUSTSEC-2026-0215` (`smallstr`, pulled by Yrs; tracked at
<https://github.com/y-crdt/y-crdt/issues/755>), and
`RUSTSEC-2026-0370`, `RUSTSEC-2026-0371`, `RUSTSEC-2026-0372`
(`zvariant`, `zbus_names`, `zvariant_derive`, pulled by the upstream AccessKit
Unix adapter while it still uses zbus 5; tracked at
<https://github.com/AccessKit/accesskit/issues/881> and already ignored by
AccessKit in PR 834). Remove each entry when its upstream dependency migrates.
`cargo deny` (licenses/bans) remains a future step.

### 3.4 Remote and webhook checks

- `tests/webhooks.rs` covers the persistent outbox, restart delivery,
  dead-lettering and requeue.
- `tests/remote.rs` covers the remembered session file (Unix mode `0600` and
  protected Windows DACL), login, REST/CRUD/CRDT, WebSocket behavior, delayed
  writes and reconnects; the release workflow runs the platform test on each
  runner.
- The webhook worker interval can be shortened for a manual check with
  `ION_OF_NOTES_WEBHOOK_INTERVAL_SECS=1` when running `--serve`.
- Use Disconnect to clear a remembered session. Removing metadata alone can
  leave a native credential or private fallback token. Test both providers
  with isolated fixtures in `tests/credentials.rs`.

### 3.5 Performance harness

`tests/perf.rs` is the deterministic load harness (spec-097, extended by specs
258, 267, 270, 285 and 286). It is skipped in the default gate and only
measures when explicitly enabled. For release numbers use the release profile
with one test thread:

```sh
ION_OF_NOTES_PERF=1 cargo test --no-default-features --test perf -- --nocapture
$env:ION_OF_NOTES_PERF='1'
cargo test --locked --release --no-default-features --test perf -- --nocapture --test-threads=1
```

It covers 1k/10k/50k block load/serialize/search/CRDT, copy-on-write snapshot
retention, lazy history encoding, concurrent collaborative HTTP/SQLite
requests and cold/warm whole-document history persistence through the JSON and
SQLite save paths. The assertions are correctness assertions, so the harness is
safe on any machine; the numbers are indicators for the persistence roadmap,
not release budgets.

## 4. What each layer tests

```mermaid
flowchart LR
    subgraph Domain
        M[model.rs]
        C[collab.rs]
        T[templates.rs]
        S[shortcuts.rs]
    end
    subgraph Application
        SV[server.rs]
        CL[client/mod.rs]
    end
    subgraph Infrastructure
        ST[store.rs]
        CS[collab_store.rs]
        H[server/http.rs]
    end
    subgraph Presentation
        UI[ui helpers]
        I18[i18n.rs]
    end
    M --> TM[tests/model.rs]
    C --> TC[tests/collab.rs]
    T --> TT[tests/templates.rs]
    S --> TS[tests/shortcuts.rs]
    SV --> TSV[tests/server.rs]
    CL --> TCL[tests/client.rs]
    ST --> TST[tests/store.rs]
    CS --> TCS[tests/collab_store.rs]
    H --> TSV
    UI --> TUI[tests/ui.rs]
    I18 --> TI[tests/i18n.rs]
```

### Domain tests

- **model:** tree operations, duplicate ids, subtree deletion, breadcrumbs,
  ranked search, plain text, JSON round-trip, todo toggle, block kind change,
  version bump, `PageDiff`, the derived index and its safe fallback,
  `WorkspaceSettings`, page flags and comments, archived filtering.
- **collab:** role/access labels, seeded owner and general access, invite,
  most-specific-first access, sync cursor, markdown/CSV export, realtime
  contract, version retention and newest-first order.
- **templates:** unique ids, stable page/block ids, purpose → template mapping.
- **shortcuts:** exact lookup, no ambiguous combos, context guard (focus,
  pointer, modifiers).

### Application tests

- **server:** every route, envelope shape, `400`/`404`/`500`, HTTP parsing and
  formatting, concurrent connections.
- **client:** typed methods, `ClientError::Http`/`Decode`/`Encode`, per-page
  update, version reads.

### Infrastructure tests

- **store:** atomic save, load, seed on missing file, no temporary file left.
- **collab_store:** round-trip, missing/corrupt file (seed vs preserved), restart restore, failing
  store → `500`.
- **server/http:** covered through `tests/server.rs`; no separate crate.

### Presentation tests

Pure helpers, headless frame regressions in `tests/ui.rs` and
`tests/visual_matrix.rs`, and opt-in `--screenshot` captures cover the
desktop presentation surfaces; native visual comparison remains manual.

## 5. Test doubles and ports

The ports are small, so fakes are small:

| Port | Fake / adapter | Used for |
| ---- | -------------- | -------- |
| `WorkspaceApi` | `StubApi` in `tests/client.rs` | force status codes and malformed bodies |
| `WorkspaceApi` | real `WorkspaceServer` | most client and integration tests |
| `WorkspaceStore` | `RecordingStore`, failing store | prove injection and error propagation |
| `CollabStore` | failing store | prove `500` on collaboration writes |
| `NoStore`, `NoCollabStore` | null objects | in-memory server |

```mermaid
classDiagram
    class WorkspaceApi {
        +handle(request) ApiResponse
    }
    class WorkspaceStore {
        +persist(workspace) Result
    }
    class CollabStore {
        +persist(collab) Result
    }
    WorkspaceApi <|.. WorkspaceServer
    WorkspaceApi <|.. StubApi
    WorkspaceStore <|.. JsonStore
    WorkspaceStore <|.. NoStore
    WorkspaceStore <|.. RecordingStore
    CollabStore <|.. JsonCollabStore
    CollabStore <|.. NoCollabStore
```

## 6. Writing a new test

1. Put it in the crate that matches the module under test.
2. Use a unique path from `tests/common/mod.rs` for anything on disk.
3. Assert observable behavior, not private structure.
4. Name the test after the rule it protects
   (`sync_log_returns_only_changes_after_the_cursor`), not after the function.
5. Run it and **observe red** before writing the implementation.
6. Run the whole suite; a new test must not rely on another test's state.

Example shape:

```rust
#[test]
fn version_history_keeps_the_newest_fifty_snapshots() {
    // arrange: a page and 55 versions
    // act: record one more version
    // assert: 50 remain, newest first, other pages untouched
}
```

## 7. Determinism checklist

- Use `tests/common::temp_path("name")`, not a fixed file name.
- Never assert on `jiff::Timestamp::now()` values; assert that a timestamp is
  non-empty or that it changed.
- Bind the loopback listener to `127.0.0.1:0` and read the assigned port.
- Join threads and drop listeners before the test returns.
- Do not depend on environment variables unless the test sets them itself.

## 8. Visual verification

Unit tests cannot prove the window looks right. After a UI change:

```sh
cargo run -- --screenshot shots/now.png
```

Then compare the PNG by eye with the reference pictures supplied in the task
prompt. Use the preview hook to open a specific state:

```sh
ION_OF_NOTES_SHOW=settings-general cargo run -- --screenshot shots/settings.png
```

The hook is inert in normal runs and in the rebuild check.

## 9. What is intentionally not tested

- GPU rendering and pixel-exact layout (verified visually).
- Real email delivery, real AI model output, and real network services.
- The original product's server behavior (unknown and out of clean-room scope).
- Production-grade PostgreSQL/Redis adapters and multi-node realtime fan-out (optional adapters exist; multi-node operation is not implemented).

## 10. v2 contract tests

The public-API alignment roadmap (specs 030–038) adds new test areas. The
specs 030–038 are implemented:

| Area | Test crate |
| ---- | ---------- |
| v2 versioning, errors, capabilities, request IDs | `tests/contract.rs` (implemented) |
| pagination and list envelopes | `tests/pagination.rs` (implemented) |
| rich text, block metadata, block children | `tests/blocks.rs` (implemented) |
| page properties, data sources, property items | `tests/properties.rs` (implemented) |
| views, filters, sorts, queries | `tests/views.rs` (implemented) |
| comments, users, files, uploads | `tests/comments.rs` (implemented) |
| webhook verification, signatures, retries | `tests/webhooks.rs` (implemented) |
| rate/size/block limits | `tests/limits.rs` (implemented) |
| Axum HTTP adapter and B5 contract suite | `tests/web.rs` (implemented) |
| sessions, Argon2id, SQLite, JSON migration | `tests/auth.rs`, `tests/sqlite_store.rs` (implemented) |
| WebSocket change feed and presence | `tests/realtime.rs` (implemented) |
| TLS webhook sender and shared SQLite limits | `tests/webhooks.rs`, `tests/shared_limits.rs` (implemented) |
| Yrs CRDT text merge and WebSocket sync | `tests/crdt.rs` (implemented) |
| client Yrs session and awareness | `tests/ui_crdt.rs`, `tests/realtime.rs` (implemented) |
| remote REST/WebSocket transport | `tests/remote.rs` (implemented) |

These are written before implementation, following the same red → green rule.
Contract tests drive the real `Client` against the v2 mock, not against the
public Notion service.

## 11. Definition of done for a spec

- [ ] Tests were written first and observed red.
- [ ] `cargo test --all-targets` is green.
- [ ] `cargo clippy --all-targets -- -D warnings` is clean.
- [ ] `cargo fmt --check` is clean.
- [ ] `--screenshot` was checked if the UI changed.
- [ ] Requirements, data model, ADR, docs and `CHANGELOG.md` are updated.
- [ ] The spec is committed with a message naming it.















## Multi-process crash recovery (spec-368)

cargo test --no-default-features --test crash_recovery spawns child test processes against one SQLite database, kills a writer after acknowledged snapshots, reopens the database with leftover WAL/SHM state and verifies PRAGMA integrity_check plus committed state. A concurrent two-process writer test verifies snapshot integrity after simultaneous writes.


## Scheduled performance baseline

The weekly/manual .github/workflows/performance.yml job runs the release bench_report artifact on ubuntu-24.04, uploads it, restores/saves a baseline for the same runner image (bootstrapping one from the current artifact when absent) and compares p95 plus per-scenario bytes. Baselines are keyed per schema/OS/profile/CPU/threads environment class; environment mismatches fail unless explicitly approved. Refresh the repository baseline with GITHUB_SHA=<commit> ION_OF_NOTES_BENCH=1 ION_OF_NOTES_BENCH_OUT=perf/baseline.json cargo test --locked --release --no-default-features --test bench_report -- --nocapture --test-threads=1. Local comparison: set ION_OF_NOTES_BENCH_CURRENT=<artifact> and run cargo test --release --no-default-features --test bench_compare -- --nocapture. The default PR gate does not run timing assertions.

The opt-in write coordination harness (spec 392) records correlated request, mutex wait and lock hold percentiles per operation family with ION_OF_NOTES_WRITE_BENCH=1 cargo test --locked --release --no-default-features --test write_coordination -- --nocapture --test-threads=1. Its default test invocation is a no-op.
