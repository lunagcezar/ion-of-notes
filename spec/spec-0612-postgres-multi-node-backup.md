# Spec 612 — PostgreSQL multi-node backup and restore

## Scope and evidence

The SQLite workspace bundle does not cover multi-node deployments whose
authoritative state is PostgreSQL plus either the `cluster_content_objects`
table or `ION_OF_NOTES_SHARED_CONTENT_DIR`. This spec adds a self-hosted
PostgreSQL logical-backup bundle script and verified restore script, and
documents where native PITR (`pgBackRest`/WAL-G) plus coordinated content
snapshots are required for larger installations.

## Acceptance and tests

- Given `ION_OF_NOTES_POSTGRES_URL` and a writable destination, then
  `scripts/bash/backup-postgres.sh` runs `pg_dump --format custom --dbname <url>
  --file <staging>/database.dump`, verifies the dump with
  `pg_restore --list`, optionally archives `ION_OF_NOTES_SHARED_CONTENT_DIR`
  as `content.tar.gz`, writes a versioned manifest with SHA-256 hashes and a
  `COMMITTED` marker, publishes the bundle atomically under a unique directory
  and cleans staging; the database URL/password is never printed.
- Given shared content, then the bundle includes a tar archive of the content
  root and the manifest records its SHA-256; without shared content the
  database dump alone includes PostgreSQL content rows and the manifest marks
  it omitted.
- Given a pg_dump failure or missing URL, then the script fails non-zero, leaves
  no published bundle/staging directory and does not claim success.
- Given `scripts/bash/restore-postgres.sh <bundle>` with a fresh target database and
  fresh `ION_OF_NOTES_SHARED_CONTENT_DIR`, then it verifies `COMMITTED`,
  manifest format, hashes and archive inventory before restoring; it runs
  `pg_restore --exit-on-error --single-transaction --no-owner --no-privileges`
  and extracts content into a fresh directory, refusing tampered/missing or
  non-empty destinations.
- Given documentation, then the multi-node guide describes this bundle plus
  `pgBackRest`/WAL-G PITR for critical installations, consistency between DB
  and shared files (quiesce or transactional content table), restore ordering,
  and how to pass the bundle to Restic; scripts are listed in `scripts/README`.

## Test scenarios

`tests/postgres_backup.rs`: Unix fake `pg_dump`/`pg_restore` backup roundtrip
with shared files, manifest/hash/COMMITTED/private permissions/no secret leak,
failure/missing config cleanup, restore success/tamper/non-empty destination/
missing marker; script/docs drift checks cross-platform.

## Plan

Add `scripts/bash/backup-postgres.sh` and `scripts/bash/restore-postgres.sh`, document
multi-node backup/restore/PITR boundaries, add tests and record spec/docs.
