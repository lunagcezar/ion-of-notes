# Spec 0827: Conventional conflict comparison and resolution UI

## Purpose and scope

Close R32-06. Expose product controls for conventional workspace conflicts:
a panel with summary, comparison of local/remote conflict values, explicit
Keep my version / Use remote version / Save as copy actions, remote confirmation
before discarding local drafts, and command-driven apply wiring. Localize all
copy in en, pt-BR and eo.

## Evidence used

- R32 static finding that resolution methods existed but no conventional UI
  controls called them.
- Shared conflict policy/resolver from specs 0810/0826 and E2EE comparison UX
  pattern from spec 0738.

## Acceptance criteria

- **Given** a conventional conflict, **then** the content area shows a
  conflict panel with compare/keep-local/keep-remote/save-copy controls.
- **Given** compare clicked, **then** local and remote values for each conflict
  are shown side by side.
- **Given** Use remote clicked, **then** confirmation is required before
  discarding drafts; cancel returns to conflict state.
- **Given** confirm remote clicked, **then** resolution runs and panel clears.
- **Given** all locales, **then** new copy keys exist and translate.

## Test scenarios

- `tests/ui.rs::conventional_conflict_panel_compares_and_confirms_remote_resolution`
- `tests/i18n.rs` locale completeness suite.

## Plan and task list

1. Add conventional conflict view module and commands/state.
2. Render panel inside conventional content with compare preview and remote
   confirmation.
3. Add translations and UI/i18n tests; verify and commit.

## Verification

- UI regression passed: panel visible, comparison shows both titles, cancel
  keeps conflict, confirm resolves and clears panel.
- i18n suite 10 passed with new keys present in all locales.
