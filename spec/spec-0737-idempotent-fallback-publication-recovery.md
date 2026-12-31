# Spec 0737: Idempotent fallback publication recovery

## Purpose and scope

Close R24-07: the fallback package publisher recorded only coarse phases, so
recovery after moving the package directory to backup while the archive was
still public installed a new package, failed pair verification, then deleted
the still-public old archive during rollback. A second recovery could leave
both public paths missing. Recovery now reconciles each artifact from the
staged generation, backup and public path, rolls forward or back
idempotently, and never deletes an original path without a verified backup.

## Evidence used

- R24-07 reproduction: abrupt exit after package backup left directory absent
  and archive V1 public; first recovery failed and second recovery removed both
  public paths.
- Specs 0704, 0722 and 0729 generation publication, legacy migration and
  journaled fallback publication.

## Acceptance criteria

- **Given** an already verified public pair with a journal, **then** recovery
  keeps that pair and cleans leftover generation/backups/journal.
- **Given** interruption after backing up either the package directory or the
  archive, **then** recovery produces a complete verified V1 or V2 pair.
- **Given** interruption after installing either new artifact, **then**
  recovery completes the remaining artifact and verifies the new pair.
- **Given** recovery itself is interrupted or repeated, **then** the next
  recovery reaches the same complete verified pair without deleting both
  public paths.
- **Given** journal writes, **then** the temporary file and containing
  directory are synchronized before relying on the journal.

## Test scenarios

- `tests/deployment.rs`:
  `fallback_publication_recovers_after_abrupt_exit` extended with package
  backup, archive backup and archive install crash points, each followed by two
  recovery runs and pair verification.

## Plan and task list

1. Extend the abrupt-exit deployment regression across backup and install
   interruption points with repeated recovery.
2. Reconcile each public artifact from generation/backup/public state; prefer
   verified roll-forward and make rollback idempotent without deleting an
   unbacked-up original.
3. Add journal file/directory synchronization.
4. Run deployment tests; update docs/changelog/index.

## Verification

- Green: deployment fallback regression passes across all interruption points
  and repeated recovery leaves a verified matching package/archive pair.
