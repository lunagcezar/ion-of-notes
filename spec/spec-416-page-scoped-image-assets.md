# Spec 416 — Page-scoped image asset authorization

## Purpose and evidence

Resolve R7-08. Workspace image assets are returned wholesale in member
workspace projections and by `/api/v2/media/{id}` without page access checks,
so a guest can read images belonging to unshared pages.

## Acceptance criteria

- Image assets carry owning page (or creator/page) scope; page icon, cover and block images uploaded for a page resolve to that page.
- Workspace projections omit assets whose owning page is not readable; `GET /api/v2/media/{id}` returns 403/404 when the connection cannot read the owning page, and owner/workspace-level assets follow defined owner rules.
- Uploading with `page_id` records ownership and authorizes the destination; legacy assets without ownership have an explicit safe fallback (owner-only or workspace-public documented).
- Authorization tests verify a guest with access to one page cannot read another page's asset via projection or media endpoint.

## Test scenarios (written before implementation)

- `tests/authorization.rs` / `tests/media.rs` — cross-page asset projection and direct GET rejection, shared-page asset success.

## Design

Extend `ImageAsset` with optional `page_id` (serde default for legacy) or derive ownership from page references, enforce in `ReadView::project_workspace` and media handler, and update upload paths to set ownership.

## Plan

- [x] Add asset ownership metadata and upload binding.
- [x] Filter projections and media reads by page access.
- [x] Add authorization regressions.

## Verification

- Green, `cargo test --locked --no-default-features --test authorization --test media`.
- Page uploads record `page_id`; UI page icon/cover/block-image creation binds
  ownership. Guest projection includes only readable-page assets, direct asset
  GET returns 403 for unshared/legacy assets, and owner reads remain complete.
