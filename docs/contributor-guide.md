# Contributor guide — ion-of-notes

This guide is for humans and agents making changes. It explains the project's
Spec-Driven Development (SDD) and Test-Driven Development (TDD) loop, where
code belongs, and how to verify a change.

## 1. Prerequisites

- Rust 1.100.1 (edition 2024), selected by `rust-toolchain.toml`; `cargo`.
- Windows is the primary desktop target; the code is otherwise portable.
- No database, web server or Node.js toolchain is required.
- Docker + Compose are optional, only for the server container.
- Ollama is optional (AI assistant only).

## 2. Commands

```sh
cargo build                     # compile the desktop app
cargo test --all-targets --no-default-features   # 235 core tests
cargo test --features desktop --test ui --test fidelity --test ui_crdt --test screenshot  # 26 desktop tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run                       # desktop window
cargo run -- --serve 127.0.0.1:8787
cargo run -- --screenshot shots/now.png
cargo build --release --no-default-features --bin ion-of-notes-server  # headless server
docker compose up --build       # server + ion-data volume

# One command for fmt + clippy + tests + Markdown checks:
pwsh -File scripts/powershell/quality.ps1
```

CI runs formatting, clippy, tests, a release build and a
`cargo audit --deny warnings` security job. GitHub uses
`.github/workflows/ci.yml` on Windows plus a Linux
container smoke job; GitLab uses `.gitlab-ci.yml` on Linux and runs the same
`scripts/powershell/quality.ps1` gate. Actions and base images are pinned; Renovate
proposes updates.

## 3. The SDD/TDD loop

```mermaid
flowchart TD
    IDEA[Feature or bug] --> SPEC[Write spec/spec-NNNN-*.md]
    SPEC --> TESTS[Write failing tests in tests/]
    TESTS --> RED[cargo test: observe red]
    RED --> IMPL[Implement the smallest green change]
    IMPL --> GREEN[cargo test: observe green]
    GREEN --> REFACTOR[Refactor without behavior change]
    REFACTOR --> DOCS[Update requirements/data model/ADR/docs]
    DOCS --> SHOT[Run --screenshot and compare]
    SHOT --> COMMIT[Commit with the spec number]
```

Rules:

1. **No production code without a failing test first.** For a pure refactor,
   the existing suite is the regression guard and the red step is a compile
   failure when the new module is declared before the code moves.
2. **One spec covers one implementation cycle.** For a batch,
   [commit each verified item and continue](../.agents/skills/project-sdd-workflow/SKILL.md#batch-delivery).
   If a spec grows, split it into the next
   numbered spec.
3. **Tests never live in `src/`.** Every test is an integration test in
   `tests/`; shared helpers live in `tests/common/mod.rs`.
4. **A completed spec is committed in the same session.** The commit message
   names the spec.

## 4. Spec template

```markdown
# spec-NNNN — Short title

## Purpose and scope
What this session changes, and what it deliberately does not.

## Evidence
Pictures, public docs, code findings, requirements.

## Acceptance criteria
Given / When / Then.

## Test scenarios (written before implementation)
Which test crates and test names.

## Design
Where the code goes and why.

## Plan / tasks
- [ ] ...
```

See `spec/README.md` for the index and status of every spec.

## 5. Where code belongs

```mermaid
flowchart LR
    DOMAIN[model / collab] --> APP[server / client]
    APP --> INFRA[store / server-http / ollama]
    APP --> PRES[ui]
    BOOT[app.rs] --> PRES
    BOOT --> INFRA
```

| Concern | Location | Test file |
| ------- | -------- | --------- |
| Entity/field/invariant | `crates/ion-model/src/*` (facade in `src/model.rs`) | `tests/model.rs` |
| Collaboration DTO/state | `src/collab.rs` | `tests/collab.rs` |
| Export | `src/collab/export.rs` | `tests/collab.rs` |
| Use case | `src/server/usecases/*` | `tests/server.rs` |
| Route adapter | `src/server/routes/*`, `src/server/handlers/*` | `tests/server.rs`, `tests/contract.rs` |
| Typed client | `src/client/mod.rs` | `tests/client.rs` |
| Persistence port/adapter | `src/store.rs` | `tests/store.rs`, `tests/store_port.rs` |
| HTTP adapter | `src/server/http.rs` | `tests/server.rs` |
| Composition root | `src/app.rs` | `tests/app.rs` |
| UI state/commands | `src/ui/commands.rs`, `view.rs`, `app.rs`, `apply.rs` | `tests/ui.rs` |
| Rendering | `src/ui/render/*` | pure helpers in `tests/ui.rs` |
| Dialogs | `src/ui/dialogs/*` | pure helpers in `tests/ui.rs` |
| AI adapter | `src/ollama.rs` | `tests/ollama.rs` |
| Templates | `src/templates.rs` | `tests/templates.rs` |
| Locales | `locales/*.yml` | `tests/i18n.rs` |

## 6. Adding a feature end-to-end

### 6.1 Domain field or rule

1. Add the field to the entity in the matching `crates/ion-model/src/*` module with a
   serde default for backward compatibility.
2. Update `Workspace` equality/diff if the field affects persistence.
3. Add a test in `tests/model.rs` for defaults, round-trip and behavior.
4. Update `docs/data-model.md`.
5. If the field changes the workspace shape, ensure `PageDiff` falls back to
   the full snapshot path when appropriate.

### 6.2 Server route / DTO

1. Add the DTO in `src/collab.rs` or the matching `crates/ion-model/src/*` module (serde,
   no egui/socket/file types).
2. Add the rule to `src/server/usecases/`, then adapt it in
   `src/server/routes/v1.rs` and `src/server/handlers/shared.rs`; register the
   capability in `src/server/routes/capabilities.rs` and add it to the
   `tests/contract.rs` route table.
3. Persist through `WorkspaceServer::write` or `persist_collab`; return `500`
   on storage failure.
4. Add a typed method in `src/client/mod.rs`.
5. Add tests in `tests/server.rs` and `tests/client.rs`.
6. Update `docs/api-contract.md`, `docs/data-model.md` and ADR-003 if the
   contract changed.

### 6.3 UI surface

1. Add the state fields to `IonOfNotesApp` (`ui/app.rs`) and `ViewState`
   (`ui/view.rs`).
2. Add `Command` variants and their flush/lock classification in
   `ui/commands.rs`.
3. Apply them in `ui/apply.rs`; keep persistence through `Client`.
4. Render in `ui/render/*` or `ui/dialogs/*`; collect commands, never mutate
   server state directly. Use the layout tokens from `src/ui/constants.rs`
   (see `docs/ui-guidelines.md` for alignment, margins, padding and how to add
   a token).
5. Add pure helper tests where possible; otherwise verify with `--screenshot`.
6. Add a `ION_OF_NOTES_SHOW` preview hook if the state is otherwise hard to
   capture.

### 6.4 Translation

1. Add the key to `locales/en.yml`, `locales/pt-BR.yml` and `locales/eo.yml`.
2. Use `i18n::t("key")` (or `i18n::t_count` for `%{count}`).
3. Keep internal state keys (for example Library tab names) in stable English;
   translate only the display label.
4. Run `cargo test --test i18n` to check key completeness.

### 6.5 Public API v2 work

1. Read `docs/research/public-api-analysis.md` and the relevant spec (030–038).
2. Add v2 DTOs behind the existing ports; do not change v1 routes.
3. Put pure logic in a new `crates/ion-model/src/*` or `src/server/*` module, not in a
   render function.
4. Add contract tests before implementation; v2 errors use stable codes.
5. Keep the clean-room rule: public docs only, no captures.
6. Update `docs/api-contract.md`, `docs/data-model.md` and the ADR if a
   decision changes.

### 6.6 Starter template

1. Add a `Template` entry in `src/templates.rs` with blocks/rows.
2. Add or update a test in `tests/templates.rs`.
3. The template library and onboarding pick it up automatically.

## 7. Testing

See `docs/testing.md` for the full strategy. In short:

- pure logic → `tests/model.rs`, `tests/collab.rs`, `tests/ui.rs`;
- persistence → `tests/store.rs`, `tests/store_port.rs`;
- server/client → `tests/server.rs`, `tests/client.rs`;
- composition → `tests/app.rs`;
- end-to-end → `tests/integration.rs`;
- screenshots → `--screenshot`, compared by eye with the reference pictures
  supplied in the task prompt.

Tests must be deterministic: unique temp paths, no wall-clock assertions, no
listeners left behind.

## 8. Preview hooks

`ION_OF_NOTES_SHOW` opens one pictured state for `--screenshot`:

```text
library | share | inbox | settings | settings-general |
settings-people | settings-offline | settings-server | search | tasks | newtab | ai |
shortcuts | iconpicker | pageactions | discussions | onboarding | templates
```

`ION_OF_NOTES_LOCALE=en|pt-BR|eo` selects the initial locale.

Normal runs never set these variables.

## 9. Code style and architecture rules

- Private by default; `pub(crate)` for crate sharing; `pub use` for facades.
- One coherent responsibility per module; do not split by line count or
  one-struct-per-file.
- Domain independent of egui/eframe/JSON/sockets.
- Ports only at real boundaries (`WorkspaceApi`, `WorkspaceStore`,
  `CollabStore`).
- Errors: `Result` in library code, no `unwrap()` on user input; specific error
  types per context.
- UI copy: short, neutral English; no copied brand names/logos/long text.
- Use `i18n::t` for user-visible labels.
- Keep the palette centralized (`ui/palette.rs`).

## 10. Common pitfalls

- **Direct server mutation from render code:** forbidden. Push a `Command` and
  apply it through `Client`.
- **Forgetting the diff:** a new workspace-level field must be compared in
  `Workspace::diff`; otherwise it will not persist.
- **Page-level vs workspace-level writes:** page edits use `PATCH`; added,
  removed, reordered pages or settings changes need the full `PUT`.
- **Stale index:** direct `Workspace.pages` mutation bypasses the index; use
  `add_page`/`remove_page` or expect the safe linear fallback.
- **Archive filtering:** new page lists must decide whether archived pages are
  visible (`pages_for_view`, sidebar tree, search).
- **Version growth:** every page edit records a version; retention is 50 per
  page.
- **Locale keys:** missing keys fail `tests/i18n.rs`; add all three locales.
- **Clean room:** do not add captured traffic, proprietary assets or copied
  text. See `docs/research/clean-room.md`.

## 11. Commit checklist

- [ ] Spec written and linked from `spec/README.md`.
- [ ] Tests written first and observed red (or compile-red for refactors).
- [ ] Core and desktop test passes green (`scripts/powershell/check-tests.ps1`; logs in `target/gate-logs/` if it fails).
- [ ] `cargo clippy --all-targets -- -D warnings` clean.
- [ ] `cargo fmt --check` clean.
- [ ] `scripts/powershell/check-whitespace.ps1` clean over the committed range.
- [ ] `--screenshot` checked if the UI changed.
- [ ] Requirements/data model/ADR/docs/changelog updated.
- [ ] Commit message names the spec.
