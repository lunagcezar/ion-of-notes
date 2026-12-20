# Spec 420 — Architecture and documentation inventory consistency

## Purpose and evidence

Resolve R7-12. AGENTS architecture tree misses new modules; spec work-status
rows contradict implemented cluster specs; docs index ADR range stale and test
encodes it; Android capability docs disagree with `PlatformCapabilities`.

## Acceptance criteria

- AGENTS module tree reflects actual filesystem modules (including cluster, ops, credential_store, media, app/platform, media_staging, ui media modules, handlers).
- spec/README work-status rows no longer claim multi-node out of scope/deferred contrary to specs 401-408; single canonical status.
- docs/index ADR range lists all existing ADRs (ADR-022/023); tests derive from files rather than hardcoding stale strings.
- Android capability docs match `PlatformCapabilities`; tests assert Android keyboard/physical keyboard and other capability values against the table.
- Automated documentation test checks module inventory, ADR references, status contradiction and Android table parity.

## Test scenarios (written before implementation)

- `tests/docs.rs` / `tests/architecture.rs` / `tests/android.rs` — dynamic inventory/ADR/capability tests.

## Design

Regenerate AGENTS/doc module inventories from actual tree, remove legacy status rows, update index ADR references, and add file-derived checks.

## Plan

- [x] Reconcile AGENTS tree, work status, ADR range and Android capabilities.
- [x] Replace stale literal tests with dynamic checks.
- [x] Run docs/architecture/android suites.

## Verification

- Green, `cargo test --locked --no-default-features --test docs --test architecture` and `cargo test --locked --test android`.
- AGENTS.md lists every source module and no stale paths; spec/README.md
  removes the multi-node deferral/out-of-scope contradictions; docs/index.md
  ADR range is derived from the ADR files (through ADR-023); Android
  capability table matches `PlatformCapabilities` and `InputProfile` including
  keyboard shortcuts and physical keyboard.
