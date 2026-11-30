# spec-169 - Custom emoji, upload and clipboard paste

- Status: blocked (2026-11-30) - dependency and format decision required
- Related: `spec-168`, `docs/upload-security.md`, `docs/backlog.md`

## Purpose and scope

Add workspace custom emoji: a name plus an image, shown in the Custom section,
and an Upload tab that accepts the listed image formats and `Ctrl+V` of an
image or image link. The security review is complete; implementation is blocked
on which decoders/SVG policy ship in the first increment.

## Acceptance criteria (planned)

A1. **Given** the Custom section, **then** a `+` tile opens **Add custom
emoji** with a name and an image, Cancel/Save and a visible error state.

A2. **Given** a custom emoji, **then** it is workspace data, persists through
JSON/SQLite, is available to every member and appears in the grid.

A3. **Given** the Upload tab, **then** the accepted extensions are `pjp`,
`jfif`, `jpe`, `pjpeg`, `jpeg`, `jpg`, `png`, `gif`, `webp`, `avif`, `svgz` and
`svg`, with magic-byte validation and the caps from `docs/upload-security.md`.

A4. **Given** `Ctrl+V`, **then** an image or an allowed https image link becomes
the same validated Save flow, with timeout, size/ dimension caps, no redirects
to private addresses and no partial file on failure.

A5. **Given** an SVG, **then** it is either rasterized after sanitizing scripts,
external references and entities, or rejected with a clear message. It is
never rendered as active SVG.

A6. **Given** a failure, **then** no file is written outside the workspace and
no quota or cache entry is leaked.

## Test scenarios (planned)

- Unit tests for extension/magic-byte agreement, caps, URL scheme/SSRF checks,
  clipboard text vs image, sanitizer rejection and quota.
- JSON/SQLite restart round-trip for custom emoji.
- Screenshots for Custom, Add custom emoji, Upload, successful paste and each
  rejected case.
- Full gate: `pwsh -File scripts/quality.ps1`.

## Blocker

The `image` dependency currently enables PNG only. Enabling JPEG/GIF/WebP/AVIF
and adding an SVG rasterizer (`resvg`/`usvg`) is a dependency and
security-surface decision. The browser `/app` endpoint also needs the same
server-side validator. Until that is decided, the UI keeps the explicit Upload
placeholder and the Custom `+` routes to it; no untrusted bytes are decoded or
rendered.
