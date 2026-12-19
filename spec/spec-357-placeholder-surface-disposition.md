# Spec 357 - Placeholder surface disposition

Remove dead-end placeholders and wire surfaces that already have real backing
behavior. No menu entry should advertise a feature with a "soon" label when the
app can either perform the action or omit it.

## Purpose and scope

- Inventory and resolve the known placeholders:
  - page actions: "Updates & analytics", "Suggest edits", "Notify me";
  - Library views: AI, Agents, Templates;
  - compose/menu entries: "New chat", "New meeting note", "New database",
    "New agent";
  - search/new-tab suggestion "New chat".
- Wire what exists: "New database" creates a real database using the existing
  database model/command; "Templates" in Library opens the existing starter
  template library; "Notify me" hooks into the existing page-update email
  preference if a per-page control exists, otherwise hide it; remove/hide
  "Updates & analytics", "Suggest edits", AI/Agents and out-of-scope compose
  entries (chat/meeting/agent) until a future spec defines them.
- Remove "soon" badges/pills and dead `NoOp` commands; keep command
  registration, keyboard shortcut docs and search entries consistent.
- Update all locale catalogs for removed/added labels.
- Out of scope: building analytics, suggestion/track-changes, AI agents,
  calendar/meeting notes or chat (explicitly out of product scope).

## Evidence

- `src/ui/dialogs/menus.rs` contains "soon" entries and the compose menu list;
  `src/ui/dialogs/page_actions.rs` renders placeholder page actions;
  `src/ui/render/library.rs` lists AI/Agents/Templates tabs;
  `src/ui/dialogs/search_window.rs` references "New chat".
- `docs/review-findings.md` RF-C07 records these placeholders.
- Existing starter templates live in `src/templates.rs` and the library dialog
  in `src/ui/dialogs/templates.rs`; database creation already exists in the
  slash/insert menus.

## Acceptance criteria

- Given any menu, page action or Library view in the app, when it is shown, then
  it either performs its labelled action against real state or is absent; no
  "soon" badge or silently no-op entry remains for the listed surfaces.
- Given the user chooses "New database" from compose/menu, then a database
  with the chosen/default layout is created through the normal command/client
  path and persists.
- Given the user opens Library → Templates, then the existing template library
  dialog opens; AI and Agents tabs are not presented as working views.
- Given the user opens page actions, then "Move to" remains (spec 356) and only
  real page actions are listed; "Notify me" either changes the real page
  update notification preference or is removed.
- Given the user opens New tab/search suggestions, then no unsupported "New
  chat" entry sends a no-op command; New page/New database suggestions match
  implemented commands.
- Given all locale catalogs, removed strings are cleaned up and new labels exist
  in en, pt-BR and eo; shortcut help/docs do not list removed commands.
- Given UI visual-matrix and screenshot checks, removed controls leave no empty
  gap or broken layout.

## Test scenarios (written before implementation)

1. `tests/ui.rs`: menus/page actions/Library render expected real entries and
   no "soon" placeholders; New database creates and persists; Templates opens
   the dialog; unsupported views absent.
2. `tests/requirements.rs`/i18n tests: catalog completeness and no unused
   placeholder strings in all locales.
3. Command tests: no remaining registered `NoOp` placeholder commands or dead
   `Command` variants from the inventory; shortcuts table consistent.
4. `tests/visual_matrix.rs`/screenshot review for the changed menus.

## Design

- Prefer deleting unsupported entries rather than disabled controls with vague
  labels; keep real behavior in existing commands.
- Do not invent a "New database" implementation if the database block/page
  command already exists — route the menu entry to it.
- Update `docs/requirements.md`, `docs/review-findings.md` and shortcut/spec
  docs where entries are removed or wired.

## Plan

- [ ] Inventory placeholders and write failing UI/command tests.
- [ ] Wire New database, Templates and Notify me (if applicable).
- [ ] Remove unsupported entries, NoOp commands and "soon" styling; update i18n.
- [ ] Run UI/visual/i18n/docs checks and update documentation status.

## Verification

- UI tests and visual matrix confirm no dead placeholders remain and wired
  actions persist; localization tests pass for all locales.
