# Spec 409 — Persist uploads under the container data root

## Purpose and evidence

Resolve R7-01. Shipped Docker/Compose configurations never set
`ION_OF_NOTES_DATA_DIR` or an upload root, so uploads resolve under `$HOME`
on the read-only root filesystem or `/tmp` tmpfs instead of `/data`.

## Acceptance criteria

- Dockerfile and both Compose services set the application data root to `/data`, so SQLite, uploads, session metadata and media staging resolve under the mounted volume.
- The server resolves upload storage from an explicit data root/upload directory and startup/readiness rejects an unwritable or non-directory upload root instead of deferring failure to the first upload.
- Deployment tests assert the container configuration sets the data root and that no persistent path escapes `/data`.
- A Docker smoke test uploads media through the shipped service, recreates/reopens it, and verifies the bytes persist.

## Test scenarios (written before implementation)

- `tests/deployment.rs` — container/compose data-root and upload-path assertions.
- `scripts/powershell/smoke-units.ps1` / deployment smoke — real uploaded media survives container recreation.

## Design

Make the upload root derive from `ION_OF_NOTES_DATA_DIR` (`/data/ion-of-notes/uploads`) and expose explicit startup validation (`prepare_data_directory`/upload check). Set `ION_OF_NOTES_DATA_DIR=/data` in the image and Compose services.

## Plan

- [ ] Set data root in Dockerfile/Compose and derive uploads under it.
- [ ] Validate writable upload directory at server startup/readiness.
- [ ] Add deployment and upload persistence tests.

## Verification

- Green, `cargo test --locked --test deployment --test web --test store`.
- Docker image/compose set `ION_OF_NOTES_DATA_DIR=/data`; startup and `/ready`
  probe the upload directory and reject non-directories/out-of-root paths.
- `scripts/smoke_upload_persistence.py` verifies media bytes survive container
  recreation on the shipped `/data` volume (run after the image is built).
