# spec-169 - Custom emoji, upload and clipboard paste

- Status: implemented (2026-11-30)
- Related: `spec-168`, `docs/security/upload-security.md`, `docs/backlog.md`

## Purpose and scope

Add a generic workspace image-asset pipeline used by custom emoji now and by
page covers/profile photos later, plus the Custom and Upload tabs. Uploaded
files, pasted images and pasted https links all pass the same validation and
are normalized to a static PNG before storage.

## Acceptance criteria

A1. **Given** the Custom section, **then** a `+` tile opens **Add custom
emoji** with a name, an upload button, a clipboard-paste action, Cancel/Save
and a status line.

A2. **Given** a saved custom emoji, **then** it is stored as a generic
`ImageAsset { id, name, mime, data, url, width, height, kind }` on the
workspace, survives JSON/SQLite/PostgreSQL persistence and appears in the
Custom grid.

A3. **Given** the Upload tab, **then** the file picker accepts `pjp`, `jfif`,
`jpe`, `pjpeg`, `jpeg`, `jpg`, `png`, `gif`, `webp`, `avif`, `svgz` and `svg`;
the source field accepts the same formats as a path or an https URL.

A4. **Given** `Ctrl+V`, **then** an image on the clipboard is normalized
immediately, otherwise the pasted text is used as the image path/link.

A5. **Given** any source, **then** the bytes are validated before storage:
maximum 5 MB, magic-byte decoding, raster images re-encoded to WebP 90% except
1-bit PNGs (kept lossless up to 5 MB), larger pixel dimensions scaled to the
target asset side, SVG/SVGZ sanitized and kept as SVG, and SVG
scripts/entities/external references rejected.

A6. **Given** an https link, **then** only https is accepted, redirects are
disabled, loopback/private/link-local addresses are rejected, the request has
a 5 s timeout and the body is capped at 5 MB. Media names follow
`workspace-page-subpage-YYYYMMDD.webp` (or `.png`/`.svg`) with collision
suffixes (spec-346).

A7. **Given** a page icon, **then** `asset:<id>` renders the stored image in the
header, sidebar, breadcrumbs and tab; the same resolver is ready for
`PageCover` and `ProfilePhoto` kinds.

A8. **Given** a failed validation/fetch, **then** no asset is stored and the
dialog/tab shows the error.

## Test scenarios

- `tests/ui.rs`: `image_upload_validation_normalizes_and_rejects_unsafe_svg`
  covers extension policy, PNG normalization, SVG rasterization and script
  rejection.
- `tests/model.rs`: `image_assets_round_trip_with_the_workspace`.
- Screenshots: `ION_OF_NOTES_SHOW=emoji-custom` (dialog) and `asset-icon`
  (SVG asset as page icon).
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `model::ImageAsset` is the generic shape; `ImageAssetKind` currently has
  `CustomEmoji`, `PageIcon`, `PageCover` and `ProfilePhoto`.
- `Workspace.assets` is serialized in JSON and in both SQLite/PostgreSQL
  metadata blobs, so all stores share one shape.
- `ui::image_asset` owns extension/size/dimension checks, SVG sanitization and
  `usvg`/`resvg` rasterization, native file picking, clipboard image/text,
  https fetch with SSRF checks, PNG normalization, base64 storage and cached
  egui textures.
- `asset:<id>` is resolved by `draw_page_icon` through a per-frame asset
  publication in the egui context, so every page-icon call site works without a
  workspace argument.
- Custom emoji saves set the current page icon to the new asset and switch the
  picker to the Custom section.
- Upload uses the same pipeline with `ImageAssetKind::PageIcon`.

## Plan / tasks

- [x] Add the failing validation/round-trip tests and this spec.
- [x] Add the generic image asset model and store metadata.
- [x] Add validation, PNG normalization, SVG rasterization, SSRF-checked fetch,
      native picker and clipboard read.
- [x] Add Custom dialog, Upload tab and asset rendering.
- [x] Update docs, counts and screenshots.
- [ ] Browser `/app` upload endpoint uses the same validator (future surface;
      the desktop path is complete).
