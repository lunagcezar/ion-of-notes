# ADR-021 - Video playback and no-transcoding policy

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
  HTML5 `<video>` support.
- Desktop/API clients receive the stored MP4/WebM reference and may open the
  validated blob with the operating system's media handler; unsupported
  submissions are rejected with the documented format message instead of
  being converted.
- Streaming is authorized per request with the existing bearer/local auth
  boundary, serves only recorded video media ids, and returns safe MIME,
  `Accept-Ranges`, `Content-Range` and `Content-Disposition` headers.

## Consequences

- No FFmpeg/GStreamer dependency, native build or transcode worker is added.
- Accepted formats are the operator/uploader's responsibility; the UI/API
  error names MP4/WebM and the 50 MB limit.
- Embedded desktop playback and optional external-transcoder plugins require
  a future ADR with measured evidence.
