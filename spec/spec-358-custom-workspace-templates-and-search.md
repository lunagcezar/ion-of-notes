# Spec 358 - Custom workspace templates and template search

Make templates a workspace feature rather than a static starter list: users can
save a page (or its content) as a custom template, browse/edit/delete custom
templates, and search both starter and custom templates by name/description.

## Purpose and scope

- New persisted entity: workspace-scoped custom template (id, name,
  description, icon, block/page content snapshot, timestamps, creator) with
  validation (non-empty name, size bounds, no dangling page links unless
  defined).
- Model/store/API: JSON, SQLite and optional PostgreSQL persistence, plus
  create/list/update/delete; authorization follows workspace document policies
  (owner/editor rules decided consistently with existing workspace data; custom
  templates are workspace data, not local UI state).
- Client/UI: "Save page as template" action; template library lists starter and
  custom templates with sections; search/filter input; apply creates a new page
  using the same starter-template insertion path; delete/rename custom entries.
- Localization and empty/error states; existing starter catalog behavior kept.
- Out of scope: template sharing across workspaces, marketplace, versioned
  template history, AI generation.

## Evidence

- `src/templates.rs` holds the static starter catalog and page builders; the
  library dialog is `src/ui/dialogs/templates.rs`; `docs/requirements.md` and
  `spec/README.md` note custom templates/search as pending.
- Workspace persistence and data model conventions are in `docs/data-model.md`
  and `src/store/*`; client/server resource modules show the established
  endpoint shape.
- Current `/app` browser UI is minimal and does not need template support in
  this slice (unless trivial through the same API).

## Acceptance criteria

- Given a local or remote workspace, when a user saves a page as a custom
  template with a valid name, then it is persisted as workspace data and appears
  in the library after reload and after store reopen (JSON/SQLite/PostgreSQL).
- Given custom and starter templates, when the user types a query, then the list
  shows only title/description matches (case-insensitive, diacritic-tolerant
  where the existing search rules specify) and keeps starter/custom grouping.
- Given a custom template, when the user applies it, then a new page is created
  with its content through the same creation path as a starter template, with
  fresh ids and no shared mutable references to the source page.
- Given a user without permission to modify workspace templates, when they
  attempt create/update/delete via API, then the request is denied; list/apply
  follow read access rules.
- Given empty/oversized names, foreign or corrupt template payloads, or a
  failed save, when submitted, then validation errors are returned and no
  partial template/page is stored.
- Given a template is deleted while visible, then the list updates and applying
  it no longer works; starter templates stay immutable.
- Given keyboard navigation/locales, the dialog supports search, selection,
  rename/delete confirmation and localized labels in en/pt-BR/eo.

## Test scenarios (written before implementation)

1. `tests/model.rs`/`tests/templates.rs`: template CRUD/validation, snapshot
   independence (applying/editing a page does not mutate template), search
   matching.
2. Store tests (`tests/store.rs`, `tests/sqlite_store.rs`,
   `tests/postgres_store.rs` opt-in): round trip, migration/defaults, atomic
   save failures, concurrency with workspace saves.
3. `tests/web.rs`/`tests/authorization.rs`: routes, status/envelopes, role and
   workspace access rules, invalid payloads.
4. `tests/remote.rs`/client tests; `tests/ui.rs` + `tests/i18n.rs`: save-as,
   list/search/apply/rename/delete and localization.
5. Regression: starter templates and onboarding templates unchanged.

## Design

- Add a workspace-owned collection in the model persisted alongside workspace
  data; keep insertion/rendering conversion pure and reuse the starter builder
  path. Choose ids stable across sync; update `docs/data-model.md` and
  `docs/api-contract.md`.
- Extend the template dialog with a search field and custom section; keep the
  existing `templates::find` semantics for starter ids.
- API authorization: follow the workspace-level mutation rules used for
  workspace settings/assets; document the chosen role matrix.

## Plan

- [ ] Write failing model/search/persistence/API tests.
- [ ] Add model entity, store migration/round trips and server/client routes.
- [ ] Build UI save-as/search/apply/rename/delete and localization.
- [ ] Update docs and run model/store/web/ui/i18n checks.

## Verification

- Custom templates round-trip on every store, respect authorization, apply
  independently of the source page, and search correctly; starter catalog tests
  remain green.
