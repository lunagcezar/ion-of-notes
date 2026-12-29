# R18 verification and release decision

**Production gate remains blocked.** The [spec 611 checklist](e2ee.md#security-verification-and-release-gate-spec-611) applies. Spec 636 records local results and outstanding work. It grants no production approval.

## Disposition by finding

The [spec catalog](../spec/README.md) links each numbered regression, its initial failure and the targeted verification. The starting revision was `d690366`.

| Finding | Specs | Local outcome and limits |
| --- | --- | --- |
| R18-01 | 617, 634 | Encrypted mode rejects conventional editor writes, replacement and import. The graphical editor cannot yet edit encrypted pages. Inspect older stores separately for previously saved plaintext. |
| R18-02 | 618 | SQLite catalog transitions retain workspace-specific records across switches. Recovery of previously overwritten records requires an older intact backup. |
| R18-03 | 619, 635 | Default image starts the server. Backup builds use their own target. |
| R18-04 | 620 | Stable host and tags group changing staging paths for retention. Check historical snapshot groupings before pruning. |
| R18-05 | 621 | Each backup cycle releases its lock before sleeping. |
| R18-06 | 622 | Explicit recovery detaches a revoked identity without granting trust. |
| R18-07 | 630, 633 | Encrypted Share displays status and management only. Conventional invitations are disabled. MLS membership and key rotation still need integration. |
| R18-08 | 623 | Staged credentials allow setup retry after an injected interruption following enrollment. Physical power loss remains untested. |
| R18-09 | 624 | Only eligible signed legacy first devices migrate. Explicit pending records stay pending. |
| R18-10 | 625 | Reconciliation retires indexed local comparison codes. Older unindexed orphan entries may remain. |
| R18-11 | 628, 629, 631 | Copy a signed public request between profiles, compare codes and confirm. The final signed operation can deliver the envelope. Visible settings refresh automatically. |
| R18-12 | 626, 635 | Exercised a newly initialized Restic repository and compared the restored SQLite revision. |
| R18-13 | 626, 635 | Both non-root container users can write the same lock volume. |
| R18-14 | 627, 635 | Media is published before transactional database restore. A pending marker supports retry with the same verified input. Keep writers offline and use a fresh database. If interrupted near commit, inspect the database before retrying because the marker alone cannot prove rollback. |
| R18-15 | 631 | Counts include only active trusted devices for the current member and workspace. |
| R18-16 | 632, 633 | Remote operations leave the frame thread. Session and workspace checks guard completion. Local calls remain synchronous. |
| R18-17 | 628, 629, 634–636 | Separate-profile pairing and a SQLite desktop catalog to CLI restore drill exercise recovery. Encrypted page and attachment writes use the typed client. |

## Reproduce the local checks

Local result for the batch through spec 636: 959 tests passed across 91 targets, zero failures and zero ignored. Formatting and both Clippy configurations passed. Optional service checks are described separately below.

Run from the repository root. The integration tests need loopback sockets. The optional Linux rehearsals use disposable resources and require the corresponding local tools.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --no-default-features -- -D warnings
cargo test --locked --all-targets --no-fail-fast
ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --locked --test backup_restic
bash scripts/smoke-retention.sh
bash scripts/smoke-recovery.sh
bash scripts/smoke-images.sh
```

The Restic retention dry run isolated the second host. The SFTP rehearsal used a local OpenSSH subsystem over pipes. PostgreSQL 16 restored a row and matching media in a disposable container. The image rehearsal reused locally built images from this batch and checked the entry points, health, readiness and shared volume. Repeat with fresh images for the exact release revision on every target architecture.

## Evidence required to change the decision

- **Independent cryptographic review** is outstanding. Record the reviewer, exact revision, dependency advisory report, scope, findings, remediation and signed disposition. Include enrollment, migration, key delivery, recovery and revocation. The lockfile includes OpenMLS 0.10.0 with `openmls_rust_crypto` 0.7.0, HPKE 0.15.3 and AES-GCM 0.11.1.
- **Rollout evidence** is outstanding. Attach image digests, authenticated remote SFTP and retention results, restore timings against recovery objectives, alert delivery, rollback rehearsal and operator approval for the intended deployment. Use test keys and omit credentials and private content from reports.
- Recheck all spec 611 criteria, including leakage outside the fixture scan, platform credential storage and multi-device changes. Record exceptions and retain the block while any required evidence is missing.
