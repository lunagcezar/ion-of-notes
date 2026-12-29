# Spec 496 - Dynamic rolling-migration labels and pending-publication rehearsal

## Purpose and scope

Correct R14-11 and extend the R14-01 operational rehearsal: the rolling
migration script asserted schema version 8/10 separately but still emitted
hard-coded v6/v7 scenario names, messages and artifact fields, and did not
exercise pending legacy publication recovery. This spec derives schema numbers
and labels from the migration source, runs a retained-legacy and a
post-migration mixed-version publication scenario through real HTTP requests,
and guards the script with deployment tests.

## Acceptance criteria

- The script derives the previous schema version from
  `git show <PreviousRef>:src/store/postgres.rs` and the current schema from
  `src/store/postgres.rs` (`let latest = N i32;`), failing if the current
  schema is not newer than the previous.
- All schema assertions, scenario labels, messages and summary fields use the
  derived versions/names; no obsolete `v7_media_id`, `old-image-rejects-v7`,
  `Assert-SchemaVersion 8` or `schema_after = 8` remains.
- Before replacing node B with the current image, a retained legacy event and
  matching pending publication are inserted while previous-schema nodes run.
  After migration, an ordinary authenticated request succeeds, the pending
  row is acknowledged, the retained event is not duplicated, the identity maps
  to the original sequence and `last_seq` is not advanced.
- After the current schema is installed, a publication inserted in the shape
  a previous-schema node writes after migration is discovered at retry time:
  identity registered at the original sequence, pending acknowledged, event
  count one, sequence unchanged, and the request succeeds.
- The old-image compatibility guard rejects the current schema with the
  derived version mismatch message.
- `tests/deployment.rs` asserts the dynamic labels/scenarios and rejects
  obsolete hard-coded labels.

## Implementation

`scripts/powershell/smoke-rolling-migration.ps1`:

- Added `Get-SourceSchemaVersion` reading `let latest = (\d+)i32;`, computing
  `$previousSchemaVersion` from the previous ref and `$currentSchemaVersion`
  from the working tree.
- Replaced literal schema assertions and old-guard matching with interpolated
  version variables; summary records `schema_before`, `schema_after`,
  `schema_after_media_id`, `schema_after_media_sha256`, `legacy_publication_id`,
  `legacy_publication_sequence` and `late_legacy_publication_sequence`.
- Added SQL fixtures `rolling-legacy-publication` (pre-migration retained
  event + pending row) and `rolling-late-publication` (post-migration
  previous-schema publish) plus HTTP recovery requests and SQL assertions.
- Renamed scenario notes to version-derived `initial-vN-nodes`,
  `initial-vN-data`, `initial-vN-crdt`, `stage-b-schema-N-upgrade`,
  `stage-a-schema-N-upgrade`, `legacy-pending-publication-recovery`,
  `late-legacy-publication-recovery` and `old-image-rejects-schema-N`.

`tests/deployment.rs` updates the rolling script required content and checks
that obsolete hard-coded labels are absent.

## Verification

- `cargo test --locked --no-default-features --test deployment rolling_migration_rehearsal_script_covers_mixed_versions`
  passed.
- `pwsh -NoProfile -File scripts/powershell/smoke-rolling-migration.ps1 -TimeoutSec 180`
  passed on clean commit `959b471` on 2026-12-22 with PostgreSQL 16.16 and Redis
  7.4.12: `working_tree_dirty=false`, `schema_before=6`, `schema_after=11`
  (schema v11 adds `collab_versions.snapshot_sha256`, spec 500), legacy
  publication recovered at sequence 4, late previous-schema publication
  recovered at sequence 5, blocked-write-during-replacement scenario passed
  (spec 501), old v6 image rejected schema 11, and all mixed-version scenarios
  passed. Artifact: `target/rolling-migration/summary.json` plus node/guard
  logs (ignored build output).

## Remaining limitations

- Docker rehearsal still exercises a disposable Compose-free network and
  loopback ports; production TLS proxy behavior is covered by deployment
  tests and the external server smoke.
- Pending-publication fixture injection uses SQL to simulate interrupted
  acknowledgement rather than killing a process between publish and ack; the
  adapter/server Rust tests exercise the same durable state transitions and
  the script proves the migration backfill/runtime discovery through the HTTP
  path.
