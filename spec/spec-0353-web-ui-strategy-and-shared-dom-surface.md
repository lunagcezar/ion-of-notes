# Spec 353 - Web UI strategy: shared DOM client and ADR-020

Formalize ADR-020: the browser `/app` UI remains a lightweight same-origin DOM
client derived from the shared server contract and core modules, never from
compiling egui to WebAssembly or wrapping it in a WebView. Encode the guardrails
so future browser work shares validation instead of forking it.

## Purpose and scope

- Record and index ADR-020 (`docs/adr/adr-020-web-ui-strategy.md`) with the decided
  DOM approach and the rejected egui-WASM/WebView alternatives.
- Keep `/app` assets dependency-free, same-origin and CSP-restricted; no wasm
  bundle, external origin, bundler or framework.
- Guard that browser/server-only builds do not depend on egui/eframe and that
  media/validation rules live in shared core modules (spec 349) instead of JS.
- Document the remaining `/app` parity gaps and point each to its spec
  (media upload 350, account flows 348, templates 358, placeholders 357).
- Out of scope: new `/app` features, a WASM spike, server-rendered HTML, PWA
  service-worker work.

## Evidence

- `docs/adr/adr-001-stack-evaluation.md` declines WebView/Tauri for the desktop.
- `spec/spec-0153-browser-ui.md` defines `/app` as vanilla JS with `include_str!`
  assets and a restrictive CSP tested in `tests/web.rs`.
- Current `/app` has no realtime/CRDT and a minimal UI; the media upload endpoint
  does not exist yet (specs 349/350).
- `src/server/web/web_app.rs` serves the assets and security headers.

## Acceptance criteria

- Given the documentation tree, when ADR-020 is checked, then it exists, is
  linked from `docs/index.md` and this spec, and records the decision,
  alternatives and consequences.
- Given the server is built with `--no-default-features`, when web routes are
  compiled, then no egui/eframe or desktop-only crate is required by `/app`.
- Given `/app` responses, when tests inspect the HTML/JS/CSS, then only
  same-origin assets are referenced, no inline script or external origin is
  added, and the CSP remains as restrictive as spec 153.
- Given browser-side code needs image/validation behavior, when it is reviewed,
  then the rule is enforced by the server/shared core (spec 349) and JS only
  offers fast feedback.
- Given the architecture/documentation tests run, when a new dependency leaks
  egui into the server/web layer or browser JS duplicates validation rules, then
  the guard fails with a clear message.
- Given documentation, then `/app` scope, limitations and links to the follow-up
  specs are current.

## Test scenarios (written before implementation)

1. `tests/architecture.rs`: server/web modules and server-only build do not
   import `egui`/`eframe` or desktop-only modules; `/app` assets remain embedded
   strings without external references.
2. `tests/web.rs`: existing CSP/static asset test still passes; no `.wasm`
   reference or `unsafe-eval` in CSP.
3. `tests/docs.rs`/docs checks: ADR-020 indexed and links valid.
4. Manual review: browser feature work follows the shared-validation rule.

## Design

- ADR-020 is the decision record; this spec adds the enforcement tests and
  doc links.
- Keep the `/app` asset trio (`app.html`, `app.js`, `app.css`, plus manifest and
  push worker) under `src/server/web/assets/`; do not introduce a JS toolchain.
- Future screens call existing v2 endpoints; shared core modules remain the
  home for pure validation and naming.

## Plan

- [ ] Add the ADR index link and documentation updates
  (`docs/index.md`, `docs/architecture.md`, `docs/requirements.md`).
- [ ] Add architecture/web guard tests for desktop isolation, same-origin CSP
  and no WASM/external assets.
- [ ] Document `/app` parity gaps with links to specs 348/349/350/357/358.
- [ ] Run docs, architecture, web tests and fmt/clippy.

## Verification

- ADR-020 exists and is linked; architecture and web guard tests pass.
- `cargo test --no-default-features` and server-only build pass; `/app` still
  serves under the strict CSP without egui/WASM.
