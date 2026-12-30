# ADR-030 — Definitive E2EE architecture and legacy retirement

## Status

Accepted (2026-12-29, spec 0651).

## Context

The R19 review found that E2EE had grown through several generations:
workspace-derived encrypted pages and snapshots, a legacy encrypted vault,
legacy encrypted attachments and sync logs, and per-page OpenMLS groups for
shared page snapshots. There are no important historical installations to
preserve, and the project already decided that desktop and Android are native
clients while the browser is only an administrative portal.

## Decision

1. **Two explicit workspace modes.** A workspace is either *Conventional* or
   *E2EE native*. E2EE native workspaces have a consistent per-page protection
   model: persistent device identities, per-page encryption keys derived from
   the workspace content key for private pages, and per-page OpenMLS groups for
   shared snapshots. The server stores only opaque ciphertext, public device
   records, MLS delivery data and metadata.
2. **Revisioned page snapshots are the E2EE content model.** Titles, text and
   future structured block content travel inside the encrypted page snapshot.
   Real-time collaborative encrypted editing, encrypted MLS attachments and
   server-side search/export/AI for E2EE remain explicitly out of scope until a
   separate ADR defines their format and recovery.
3. **Legacy paths are retired.** The opaque encrypted vault, workspace-derived
   page sharing, legacy encrypted attachments and legacy encrypted sync logs
   are not extended or used for new writes. They remain readable only where an
   existing backup needs recovery until the removal spec completes; no new
   experimental compatibility format is introduced.
4. **Device and group lifecycle is explicit.** Local MLS group state is
   `Absent`, `Active` or `Removed`; a removed device re-joins through a fresh
   KeyPackage/Welcome and OpenMLS-supported replacement. Page refresh reports
   per-page states instead of failing the whole catalog. Save and access
   mutations carry persistent request identities and bounded receipts.
5. **Recovery is a product contract.** Full recovery policy (server backup,
   device loss, last administrator loss, all-device loss and stale offline
   devices) is defined in the recovery-policy specification that follows and in
   `docs/security/e2ee.md`, and must be tested before any production claim. Independent cryptographic
   review under spec 0611 remains required.
6. **Module boundaries move to crates incrementally.** `ion-model` stays pure
   domain data. Shared transport/DTO contracts, cryptographic protocol code,
   the typed client, storage evaluation and server extraction proceed in
   order under specs 0655–0659, preserving behavior and compiler-enforced
   dependencies.

## Consequences

- New feature work targets the E2EE native model only.
- Removing the legacy vault, sharing paths and old formats is safe after
  recovery tests and backup compatibility tests are updated.
- The browser client is not granted private-key or decryption capabilities;
  native clients own E2EE operations.

## References

- [Spec 0651](../../spec/spec-0651-e2ee-architecture.md)
- [ADR-029](adr-029-e2ee-protocol.md)

## Amendment (spec 0691)

Spec 0670 separated **product support** from **technical verification**: the
project decided E2EE may be used in production with the README E2EE production
disclaimer, while independent third-party cryptographic review and external
recovery drills remain outstanding verification items rather than a deployment
gate. The historical wording in decision 5 ("must be tested before any
production claim") is retained as the original R19 record; current status is
tracked in `docs/security/e2ee.md` and `docs/review-response.md`.
