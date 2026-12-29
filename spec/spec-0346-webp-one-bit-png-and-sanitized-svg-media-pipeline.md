# Spec 346 - Standardized media pipeline: WebP, 1-bit PNG and sanitized SVG

Normalize uploaded media without a conversion dialog. Raster images become
static WebP at 90% quality; a 1-bit PNG (black/white line art) up to 5 MB keeps
its lossless PNG encoding; vector SVG/SVGZ is sanitized and stays SVG. Every
asset receives a standardized workspace-page-date filename. The validation and
naming seam is media-neutral so a future video pipeline can reuse it and the
existing viewer frame.

## Acceptance criteria

- Given any image source (file, clipboard, link, drag/drop), when it is larger
  than 5 MB, then it is rejected before decoding, including 1-bit PNGs and
  SVGZ payloads.
- Given a raster image that is not a 1-bit PNG, when validated, then it is
  decoded, scaled to the target side if needed and stored as `image/webp` with
  quality 90 (JPEG/AVIF/WebP/GIF/PNG/color/grayscale/SVG-raster inputs).
- Given a 1-bit grayscale or indexed PNG up to 5 MB, when validated, then its
  1-bit PNG is preserved losslessly (ancillary/animation chunks stripped) and
  stored with MIME `image/png`.
- Given an SVG or SVGZ, when validated, then unsafe scripts, events,
  entities/DOCTYPE, animations, external images/references and CSS injection
  markers are rejected; the parsed static SVG is re-serialized without
  scripts/events/external references and stored as sanitized `image/svg+xml`.
  SVG/SVGZ are not converted to WebP.
- Given an asset creation point, when it stores an image, then its name is
  `<workspace>-<page>-<subpage>-<YYYYMMDD>.<ext>` based on the current page
  breadcrumbs, with `-2`, `-3`... on collisions and the extension matching the
  final MIME (`webp`, `png` or `svg`). The workspace breadcrumbs order is root
  to leaf; empty segments are skipped and non-alphanumeric characters become
  hyphens.
- Given a legacy asset already stored as PNG/base64, when the workspace loads,
  then decoding still works; new uploads follow the new policy. The local
  development database may be reset because it holds no required data.
- Given future video support, when video is added, then naming/validation/
  viewer-frame reuse the media-neutral seam without changing the image rules.

## Test scenarios and plan

1. Update image validation tests: AVIF/PNG/SVG expectations, 1-bit PNG kept,
   unsafe SVG/event/external SVG rejected, standardized name and collision
   suffix.
2. Add `image-webp` as a desktop dependency, normalize raster inputs to WebP
   90%, preserve sanitized 1-bit PNG and sanitized SVG, update compaction and
   texture decoding, and route every asset creation through the naming helper.
3. Update image/cover/viewer download filenames and MIME filters; update docs
   and specs; run image, UI, visual matrix, spelling and documentation checks;
   reset the local application database after verification.

## Verification

- `image-webp` (0.2, optional desktop dependency) encodes raster inputs to
  WebP 90%; 1-bit grayscale/indexed PNGs up to 5 MB are sanitized and kept as
  1-bit PNG; >5 MB inputs are rejected before decoding for every format.
- SVG/SVGZ is bounded-decompressed, checked for scripts/events/entities/
  external references/CSS injection, parsed with external image resolution
  disabled and re-serialized as sanitized `image/svg+xml` (not WebP).
- `canonical_media_name` produces `workspace-page-subpage-YYYYMMDD.ext` with
  collision suffixes; all asset creation paths (page icon, custom emoji,
  workspace icon, cover, block drop, account avatar texture) use the normalized
  pipeline/naming. Downloads keep the MIME extension.
- `cargo test --locked --all-targets -- --test-threads=1` (isolated profile)
  passes, along with `cargo fmt --check`, both clippy profiles and
  `scripts/powershell/check-docs.ps1`; local app database reset after verification.
