# Upload and clipboard security review

Status: implemented for the desktop (spec-169/346) and the shared server
validator/endpoint (spec-349). The browser portal does not upload page content;
spec-350.

This review covers the Custom emoji and Upload tab in the page-icon/emoji
picker: local image files, the listed image formats and `Ctrl+V` paste of an
image or an image link.

## Threat model

| Threat | Why it matters | Required control |
| --- | --- | --- |
| SVG script / external entity | SVG is XML; scripts, `file:` references, external images and XXE can execute or exfiltrate | Do not render untrusted SVG directly. Sanitize and rasterize, or reject SVG until a vetted rasterizer is available |
| Decoder exploit | A malformed image can exploit a native decoder | Keep `image`/decoder crates current; decode in-process with size caps; re-encode to a known format |
| Decompression bomb | A tiny file can expand to huge dimensions | Cap encoded bytes, decoded dimensions and allocation; reject before allocation |
| SSRF through a pasted URL | A URL can target loopback, link-local or private services | Allow only `https`; no redirects; resolve and reject private/loopback/link-local; timeout and byte cap; never proxy server-side without the webhook SSRF policy |
| Path traversal / outside workspace | A local path can point anywhere or a name can escape storage | Store under a generated workspace id, never the original path; canonicalize and verify the destination |
| Clipboard surprise | Clipboard content may be huge, a URL, or a non-image | Distinguish text vs image; cap length; require an explicit Save; never auto-fetch on focus |
| Storage exhaustion | Repeated uploads can fill disk | Per-workspace quota and per-file cap; purge unused custom emoji |
| Administrative portal | The portal exposes no document upload UI | Never inject filenames or URLs into HTML; media bytes remain a native-client/API surface with safe content type and `Content-Disposition` |

## Current dependency gate

- `image` currently enables **PNG only**. JPEG, GIF, WebP and AVIF need
  features; AVIF pulls a large encoder stack.
- SVG needs a rasterizer (`resvg`/`usvg`) plus a sanitizer pass. This is a new
  dependency and a security-sensitive code path.
- The browser portal has no page-content upload endpoint; adding one would need the same
  validation on the server, not only in the desktop client.
- `egui` has no default image loader; local files need `egui_extras` or a manual
  texture loader.

Decision needed: which formats are enabled in the first increment, and whether
SVG is accepted after rasterization or rejected. Recommendation:

1. Start with **PNG, JPEG, WebP and GIF** through the `image` crate, with the
   caps above and a manual texture loader.
2. Keep **SVG/SVGZ rejected** until a sanitizer+rasterizer is reviewed.
3. Keep **URL paste disabled** until the SSRF controls are implemented and
   tested; local file paths are enough for the first increment.
4. Store custom emoji per workspace with generated names and a quota.

## Test plan (when unblocked)

- Extension allowlist plus magic-byte sniffing; mismatches rejected.
- Oversized file, oversized dimensions and decompression bomb rejected without
  allocating the full image.
- SVG with `<script>`, external `href` or an entity is rejected (or rasterized
  without scripts).
- Pasted `file:`, `javascript:`, `data:`, loopback/http/private URLs rejected;
  `https` with a redirect to a private address rejected.
- Ctrl+V text and image paths both land in the same validated Save flow.
- Custom emoji persists through JSON/SQLite restart and is workspace-scoped.
- No file is left behind on failure; quota and purge work.
- Native client and API uploads use the same validator; the browser portal is upload-free (specs 0667–0668).

## Implemented controls

- `image` enables PNG/JPEG/GIF/WebP/AVIF; `image-webp` encodes lossy WebP 90%;
  `resvg`/`usvg` rasterizes and re-serializes SVG/SVGZ.
- All raster images are normalized to static WebP 90%, except 1-bit PNGs up to
  5 MB which keep lossless 1-bit PNG. SVG/SVGZ stay SVG after sanitization.
- SVG sanitization rejects scripts, event attributes, entities/DOCTYPE,
  animation/form/iframe tags, external hrefs and CSS injection markers, then
  stores the re-serialized static tree with external image loading disabled.
- Size is capped at 5 MB per image for every format, including SVGZ after
  bounded decompression; larger pixel dimensions within that byte limit are
  accepted and downscaled to the target asset side during normalization. AVIF
  decoding keeps its 120 MP frame safety limit.
- Asset names are standardized from workspace + page breadcrumbs + date with
  the extension matching the final MIME and numeric collision suffixes.
- https-only links, no redirects, 5 s timeout, private/loopback/link-local
  rejection and a 5 MB body cap.
- Assets are stored in the workspace as `ImageAsset` base64, not by original
  path, and are workspace-scoped.
- The shared `src/media.rs` pipeline now owns validation, normalization and
  naming for desktop and server builds; `POST /api/v2/media` validates raw
  bytes with the same policy, enforces role/page write access and the workspace
  upload quota, stores the asset in the workspace and returns its descriptor.
- Video uploads use the same naming/validation seam: MP4 (H.264/AAC) and WebM
  (VP8/VP9/Opus) up to 50 MB are sniffed by container signature without frame
  decoding and stored as workspace-scoped blob references, not base64 in the
  snapshot. Playback/streaming is spec 352.
- The historical browser page-image upload control was retired with the web editor (spec 0667); native clients use this
  endpoint, keeps a safe DOM preview/data URL and persists the page icon asset
  reference.
