# ADR-020 - Web UI strategy: DOM client over shared contracts

> Historical note (2026-12-29): document editing in `/app` was superseded and retired by [ADR-032](adr-032-native-first-clients.md) (spec 0664); the web surface is now a minimal administrative portal.

- **Status:** Accepted
- **Date:** 2026-12-19
- **Supersedes:** none; complements ADR-001 (no web view in the desktop)
- **Related:** `spec-153`, `spec-349`, `spec-350`, `spec-353`

## Context

The self-hosted server serves a small, dependency-free browser client at
`/app`. The desktop UI is eframe/egui and is tied to native windowing, local
files, SQLite and desktop-only crates. Future browser work (image upload,
templates, account flows) will otherwise duplicate validation and API rules.

## Decision

Keep `/app` as a **DOM-based client** (HTML/CSS/vanilla JavaScript served from
the Axum adapter, same origin, strict CSP, no external origins or bundler).
It is derived from the shared server contract and core modules, not from egui
rendering:

- `/app` calls the same `/api/v2` routes and uses the same server-side media
  validation and authorization as every other client.
- Business rules and validation stay in core/server; browser JavaScript only
  handles presentation, input and safe DOM updates.
- Do not compile the desktop eframe/egui UI to WebAssembly for `/app`.
- Do not add a WebView-based Android shell around `/app`.

## Alternatives considered

| Alternative | Why not chosen now |
| ----------- | ------------------ |
| Compile eframe/egui to WASM | Desktop-only dependencies/transport, remote-only mode, canvas accessibility/IME/mobile issues, larger assets and `wasm-unsafe-eval` CSP change; not a low-effort derivation. |
| Server-rendered HTML fragments | Viable later for specific screens; adds a second rendering path and JS progressive enhancement complexity now. |
| Native egui Android build | Separate target decision tracked by spec 361; it shares the native UI, not the DOM `/app`. |

## Consequences

- `/app` stays lightweight, installable as a PWA and mobile-friendly.
- Shared validation and contract tests are the single source of truth; browser
  UI feature work is incremental in `src/server/web/assets/`.
- Any future move to WASM or server-rendered UI requires a new ADR with
  measured evidence.
