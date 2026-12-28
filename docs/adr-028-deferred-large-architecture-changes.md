# ADR-028 — Deferred large architecture changes after the 2026-12 audit

- Status: Accepted (2026-12-28)
- Context: the audit's P2 list included making SQLite the desktop default,
  splitting the single Cargo package into a workspace, and end-to-end
  encryption. Each is large enough to delay the P0/P1 product work and needs
  evidence from real dogfooding first.

## Decisions

### Desktop SQLite default

**Resolved by spec 594 (2026-12-28, updated by spec 598):** the default
desktop profile now uses SQLite with direct fresh seeding, rollback cleanup
for newly created databases, schema-v6 catalog persistence and recovery tests,
while explicit JSON-path profiles remain supported. Legacy JSON profile import
and `.pre-sqlite.bak` backups were removed because there are no legacy desktop
JSON profiles to migrate. The decision below is preserved as historical
context.

Keep the local desktop profile on its JSON documents for now. The server's
SQLite adapter already has measured wins and the complete workspace
backup/restore path; switching the desktop needs an automatic migration with a
pre-migration copy, rollback, catalog/session coexistence and recovery UX that
preserve the lifecycle guarantees in ADR-018. Revisit after dogfooding has
measured the desktop workspace size and history retention, and implement it
as a separate spec with migration, backup, rollback and recovery tests.

### Cargo workspace split

**Resolved in part by spec 595 (2026-12-28):** the domain model now lives in
the `crates/ion-model` workspace crate with a compiler-enforced dependency
boundary and a stable `src/model.rs` facade. The remaining modules stay in the
root crate and are extracted feature-by-feature only when independent
versioning or a second bounded context requires it. The original decision is
kept below as historical context.

Keep the single-crate modular monolith while there is one bounded context and
one deployable product graph. The dependency direction and module tree are
enforced by architecture tests. Split only when independent versioning/build
is needed or a second bounded context appears; extract modules
feature-by-feature rather than creating layer-only crates.

### End-to-end encryption

**Resolved in part by spec 596 (2026-12-28):** `ion-model` now provides
Argon2id + AES-256-GCM client-side envelopes for workspace/page snapshots and
the server exposes an opaque `/api/v2/e2ee/vault` storage endpoint with no key
or decryption capability. Transparent server-side search/CRDT/export on
encrypted content is deliberately not claimed: those collaborative features
still require a plaintext workspace, so the encrypted mode is an opaque vault
container. Key recovery/sharing UX for that vault remains explicit future
work. The original deferral rationale is preserved below as historical
context.

Do not claim or implement E2EE in this cycle. The current model is a
self-hosted server whose operator controls the data root; SQLite/server-side
search, CRDT merge and webhooks require plaintext access. Revisit only with an
explicit threat model, key management/recovery design and a compatible
sharing/CRDT/search story. Documentation must continue to state that E2EE is
not identified rather than implying it.

## Consequences

These three items stay visible as deferred decisions instead of silent gaps.
A future proposal must include the migration/rollback, compatibility and
measurement evidence named above before changing this decision.
