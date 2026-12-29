# Backlog - ordered follow-ups

For current follow-ups see the
[current open findings](review-response.md#current-open-findings).

Specs 505-523 address the fifteenth deep code review: execution-time and
post-commit workspace/worker ownership lifetime (505-506, 516, 519), schema v12
publication timestamp defaults/repair and schema v13 legacy identity trigger
(507-508, 518), schema v14 retention index and batched pending-safe cleanup
(512), cursor-ahead reset (509), complete clustered request benchmarks and
revision-aware coherent projection reuse (510-511), COPY staging phase
breakdown (513), long-lived CRDT workload measurements (514), explicit
subscription initialization errors (515), borrowed serialization equivalence
(517), and the review ledger, skills, study guide and compatibility windows
(520-523). Specs 524-538 address the sixteenth review's projection
provenance, collaboration generation, candidate isolation/recovery, bounded
cleanup, post-commit deadline and equivalent benchmark findings. Specs 539-554
address the seventeenth review: worker renewal operation identity (schema v15
`renewal_revision`), conditional full-identity cleanup, bounded shared cleanup
with classified outcomes/metrics, deferred token-specific workspace cleanup
recovery, paged/budgeted resumable maintenance discovery, split deadline tests,
retained gate diagnostics and committed-range whitespace checks, modularized
PostgreSQL tests, measured server-lock hold during worker coordination, skills,
study guide and ledger reconciliation. Follow-up specs 555-558 close the
documented residuals: worker lease coordination moved outside the shared
server mutex, deferred cleanup persisted durably in schema v16 and recovered
across restart, periodic background resumable cluster maintenance without the
server lock, and the Docker rolling migration rehearsal recorded schema 6→16 on
2026-12-27 at commit `850af42` (`target/rolling-migration/summary.json`).

Explicit residual scope is tracked in
[current open findings](review-response.md#current-open-findings): physical
Android device/IME/accessibility checks requiring hardware and documented
opt-out adapter/truly-new-block boundaries. Specs 559-563 added PostgreSQL and
SQLite page-marker deltas, content-aware baseline COPY reuse for reparsed
blocks, in-place CRDT updates with checkpoint generation reset/compaction
protocol and larger benchmark reruns. Production multi-node adapters, the
two-container rehearsal and the recorded rolling migration (schema 6→16,
2026-12-27, commit `850af42`) passed (specs 472-501, 538, 556-557; see the
[multi-node guide](operations/multi-node.md)). Proposed numbers from reviews are
provisional. Check the [spec index](../spec/README.md) before allocating a
number.

This file records work that is **planned but not started**. Each item becomes a
numbered spec in `spec/` before implementation; the spec owns the Given/When/Then
criteria and the test list. The order below is the intended sequence unless the
person changes it.

Status: historical backlog (2026-11-30). Items implemented by specs 027, 168-169, 346, 349-350, 354-357 are retained as history; remaining pending work is tracked by specs 364-379 and `docs/adr/adr-020`/`adr-021`/`adr-022`.

## 1. Page subpage lists and Library follow-ups

Source: the person's 2026-11-30 request and the attached Library screenshots.

### 1.1 Subpage list at the end of a document

- A page with child pages shows a subpage list in its document, after the last
  block, as in the reference pictures.
- Deleting a child page from that list moves the page to the trash instead of
  deleting it permanently.
- If the user creates a block after the existing subpage list, a new subpage
  list is created after that block and contains only the subpages created after
  that point. The earlier list keeps its original set.
- The list must be a first-class block/projection so it survives reload and
  sync; it must not be a purely visual overlay.

### 1.2 Library peek

- Library can open a page in a side peek panel.
- "Switch peek mode" offers **full page**, **new tab**, **center peek** and
  **side peek**; side peek is the default.
- Closing the peek returns the mode to the default (side peek).
- Switching modes while a peek is open must not lose the selected page.

### 1.3 Delete descendants

- Deleting a page from Library or the page menu sends the page and all of its
  descendants to the trash, not just the page row.
- Restoring a page must preserve its subtree and parent relationship.

### 1.4 Sidebar "New page" removal

- Remove the "New page" row from the sidebar.
- Page creation happens through **New page** in Library (and the existing
  command/shortcut paths, if any, must be audited so no sidebar-only path
  remains).

### 1.5 Library context menu

Right-clicking a page in Library opens the Notion-style menu:

- Add to Favorites / Remove from Favorites.
- Edit icon.
- Rename.
- Open in new tab.
- Open in side peek.
- Copy link.
- Move to page (submenu).
- Move to Trash.
- A footer showing the last editor and the last-edited time.

The menu must use the existing command/client seams and be keyboard reachable.

## 2. Emoji, icon and upload picker

Status: categories, headings, active tabs, recent, localized descriptions,
custom emoji and the upload/paste pipeline are implemented in `spec-168` and
`spec-169`; the browser `/app` upload endpoint and UI were implemented in ``spec-349``/``spec-350``.

Source: the person's 2026-11-30 request and the attached picker screenshots.
This is the next picker feature after spec-164.

### 2.1 Emoji categories and sticky sections

- Categories: **Recent**, **People**, **Animals & Nature**, **Food & Drink**,
  **Activity**, **Travel & Places**, **Objects**, **Symbols**, **Flags** and
  **Custom**.
- The grid lists all emoji in category order, with a section label before each
  category.
- Scrolling past a section updates the active category tab at the bottom.
- The bottom category bar can jump to a section.
- Recent emoji persist per workspace/user and are capped (the exact cap is a
  spec decision).
- Filtering searches across categories; with a query the flat result list is
  acceptable, but the category names still resolve.

### 2.2 Custom emoji

- The Custom section has a `+` action that opens **Add custom emoji**.
- The dialog asks for an emoji name and an image, with Cancel/Save.
- Accepted image formats: `pjp`, `jfif`, `jpe`, `pjpeg`, `jpeg`, `jpg`, `png`,
  `gif`, `webp`, `avif`, `svgz` and `svg`.
- Custom emoji are workspace data (persisted and shareable), not just local UI
  state. The model/API shape must be decided before implementation.

### 2.3 Icons tab

- The Icons tab shows the Material Symbols icons now used by the app.
- Each icon has a searchable description/tooltip, for example
  `intravenous bag`.
- Icons keep English descriptions in every locale; only emoji are localized.
- The current curated `ICONS` table is a starting point; the full Material
  name/description table and its source must be decided (generated table vs a
  larger curated list).

### 2.4 Upload tab and clipboard paste

- Upload accepts the same image formats as custom emoji.
- `Ctrl+V` pastes either an image from the clipboard or a link that points to
  an image; both paths end in the same validated image.
- Pasting a link must not block the UI; show a busy/error state.
- This path must be security reviewed before coding:
  - allow only `https` (and `http` for local development if explicitly
    allowed); reject `file:`, `javascript:`, `data:` and unknown schemes;
  - cap download size and dimensions; stream with a timeout;
  - verify the bytes, not just the extension or `Content-Type`;
  - decode with the `image` crate and re-encode if practical;
  - SVG must be sanitized or rasterized (no scripts, external entities or
    remote references);
  - do not proxy arbitrary URLs through the self-hosted server without the
    existing webhook-style SSRF protections;
  - clipboard image vs text must be distinguished explicitly;
  - never write outside the workspace file store.
- The current `image` dependency only enables PNG; WebP/GIF/AVIF and SVG
  rasterization need a deliberate dependency/feature decision.

### 2.5 Emoji localization

- Emoji descriptions follow the current application locale, e.g. Portuguese
  `rosto sorridente com 3 corações`.
- Category names (`Pessoas`, `Atividade`, ...) also follow the locale.
- Icons are not localized.
- The source of localized emoji names is an open decision: Unicode CLDR
  annotations, a maintained locale data file, or a package. It must cover the
  three project locales (`en`, `pt-BR`, `eo`) and stay deterministic.
- The existing `EMOJI` catalog stores English names/keywords; the localization
  layer must not break search by English names when the UI is in another
  language unless the spec explicitly chooses that behavior.

### 2.6 Tests and security gates (when specified)

- Category membership is exhaustive and each emoji appears once.
- Section-to-active-tab mapping is a pure function and testable.
- Recent/custom persistence survives restart and JSON/SQLite round-trip.
- Upload/paste rejects bad schemes, oversized payloads, malformed images and
  unsafe SVG with no partial file left behind.
- Locale tests cover emoji names/categories in `en`, `pt-BR` and `eo`; icon
  descriptions remain English.
- Screenshots for Emoji, Icons, Upload, Custom and the category bar in both
  themes.

## Not started

Neither group has production code yet. The next step is to turn the chosen item
into a numbered spec with Given/When/Then criteria and its test list.
