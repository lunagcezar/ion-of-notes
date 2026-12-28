# Spec 595 — Cargo workspace with an independent domain crate

## Scope and evidence

ADR-028 deferred a Cargo workspace until extraction carried a real architectural
boundary. The domain model was the best first slice: it is pure data/rules and
can be compiled without UI, HTTP/WebSocket, persistence, async runtime or
telemetry dependencies. This spec starts an incremental workspace split while
keeping the root package's public `crate::model` facade stable.

## Acceptance and tests

- Given the workspace manifest, then the root package is a member and
  `crates/ion-model` is an independent workspace crate depended on by path.
- Given `crates/ion-model`, then its dependencies are limited to
  serde/serde_json/uuid/jiff/base64 and its sources contain no `crate::ui`,
  `crate::store`, `crate::server` or `crate::client` references.
- Given the root package, then `src/model.rs` is a facade re-exporting
  `ion_model::*`, preserving `ion_of_notes::model::*` imports for internal
  modules and integration tests.
- Given the container build archive, then `Dockerfile` copies `crates/` in
  addition to `src/` so the workspace builds inside the server image.
- Given documentation links and the architecture guard, then moving model
  files to `crates/ion-model/src` keeps links, module inventory and dependency
  direction checked.

## Plan

Move the model module tree into `crates/ion-model`, make the few internal
helpers needed across the crate boundary public, replace the root module with
a re-export facade, update Cargo manifests/lockfile/Dockerfile/docs links,
extend `tests/architecture.rs` and document the staged workspace split.
