# ADR-021 - Video playback and no-transcoding policy

> Historical note (2026-12-29): browser `/app` video playback was retired with the web editor (spec 0667); native clients play media.

- **Status:** Accepted
- **Date:** 2026-12-19
- **Related:** `spec-351`, `spec-352`, `docs/api-contract.md`

## Context

Spec 351 accepts MP4 (H.264/AAC) and WebM (VP8/VP9/Opus) up to 50 MB and
stores them as workspace blob references. Decoding/encoding video in the
server or desktop would add a heavy native media stack and new security
surface far beyond the project's small dependency budget.

## Decision

- **No server-side transcoding** and no mandatory embedded decoder dependency.
- The browser `/app` plays validated videos through the authenticated
  `GET /api/v2/media/blob/{id}` endpoint using HTTP Range requests and native
  HTML5 `<video>` support. Because a media element cannot send an Authorization
  header, the page exchanges its bearer session for a short-lived (120 s)
  reusable ticket bound to one blob (`POST /api/v2/media/blob/{id}/ticket`);
  the session token never appears in a stream URL.
- Desktop/API clients receive the stored MP4/WebM reference and may open the
  validated blob with the operating system's media handler; unsupported
  submissions are rejected with the documented format message instead of
  being converted. The desktop page actions menu provides a video viewer that
  lists page videos, uploads a new MP4/WebM and stages a validated copy in the
  app temp directory before handing it to the OS media handler.
- Streaming is authorized per request with the existing bearer/local auth
  boundary (or a blob-bound ticket), serves only recorded video media ids,
  checks owning-page read access, and returns safe MIME, `Accept-Ranges`,
  `Content-Range` and `Content-Disposition` headers.

## Consequences

- No FFmpeg/GStreamer dependency, native build or transcode worker is added.
- Accepted formats are the operator/uploader's responsibility; the UI/API
  error names MP4/WebM and the 50 MB limit.
- Embedded desktop playback and optional external-transcoder plugins require
  a future ADR with measured evidence.
