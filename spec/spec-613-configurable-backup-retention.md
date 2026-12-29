# Spec 613 — Extended configurable backup retention and tagging

## Scope and evidence

The initial retention contract covered daily/weekly/monthly/yearly counts and
the backup interval. Operators asked for maximum configurability. This spec
adds configurable snapshot tag, optional hourly retention, `keep-within`
windows, dry-run maintenance and configurable restore-drill tag while keeping
safe validation and defaults.

## Acceptance and tests

- Backup and maintenance scripts use `ION_OF_NOTES_BACKUP_TAG` (default
  `ion-of-notes`); maintenance rejects empty/whitespace tags.
- Maintenance supports optional positive `ION_OF_NOTES_BACKUP_KEEP_HOURLY`
  and validated `ION_OF_NOTES_BACKUP_KEEP_WITHIN` duration (rejecting invalid
  values before invoking Restic); existing last/daily/weekly/monthly/yearly,
  check subset and job-lock settings remain configurable.
- `ION_OF_NOTES_RESTIC_DRY_RUN=1` adds `--dry-run` to maintenance retention
  operations for safe policy preview.
- The restore-drill configuration accepts the same tag environment variable so
  custom-tagged snapshots are found; docs list all knobs and defaults.
- Tests exercise custom tag/hourly/keep-within/dry-run and invalid duration;
  docs drift checks ensure the variables are documented.

## Test scenarios

`tests/backup_restic.rs`: fake Restic catches extended args and rejects invalid
duration; script/docs drift check covers all new environment variables.

## Plan

Extend backup/maintenance scripts and drill config, document variables, add
spec/requirements/changelog/tests.
