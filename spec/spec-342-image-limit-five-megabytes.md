# Spec 342 - Five-megabyte image limit instead of pixel limit

Replace the image input dimensions rejection with a 5 MB per-image byte limit.
Larger pixel dimensions are accepted when the source is within 5 MB and are
scaled to the target asset dimension during normalization.

## Acceptance criteria

- Given a valid image file up to 5 MB, when it is validated, then it is
  accepted even when a side exceeds 2048 px; the normalized asset is scaled to
  the requested maximum dimension and encoded as a static PNG.
- Given an image larger than 5 MB, when it is validated or fetched, then it is
  rejected with a 5 MB size error before decoding.
- Given an unsafe SVG, when it is validated, then the SVG safety checks remain
  unchanged.
- Given a stored asset, when it is decoded for rendering, then it remains
  bounded by its normalized dimension.

## Test scenarios and plan

1. Add a UI validation test covering a >2048 px PNG within the byte limit,
   the 5 MB rejection and the new constant, then update the existing image
   asset tests if needed.
2. Raise `MAX_BYTES` to 5 MB, remove the source pixel-dimension rejection,
   keep scaling to the requested output dimension and let AVIF use the safe
   default frame size limit. Update spec 169 and documentation notes.
3. Run image/UI, formatting and documentation checks.

## Verification

- `MAX_BYTES` is 5 MB; `validate_dimensions` only rejects empty images and
  normalization scales oversized sides to the requested target dimension.
  AVIF uses the decoder's 120 MP safety default; file and URL errors name the
  5 MB cap.
- `cargo test --test ui image_limits_use_five_megabytes_not_pixel_dimensions`,
  `image_upload_validation_normalizes_and_rejects_unsafe_svg` and
  `avif_import_normalizes_to_webp` pass.

## Follow-up

Updated by `spec-346`: raster images standardize on WebP 90%, only 1-bit PNGs
stay lossless PNG (hard 5 MB input cap), SVG/SVGZ remain sanitized SVG, and
asset names use the standardized workspace-page-date filename.
