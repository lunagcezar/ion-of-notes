# Spec 0729: Recoverable fallback package publication

## Purpose and scope

Close R23-06: the non-POSIX backup/rollback publisher depended on in-process
exception handling, so abrupt termination after moving the new package but
before the archive left a mixed distribution. Stage both artifacts in a
generation, write a durable publication journal before public-path moves, and
recover by rolling forward or rolling back on the next publisher startup.

## Evidence used

- R23-06 abrupt-exit fixture: child exited after package move leaving package
  V2 and archive absent.
- Specs 0704/0722 generation publisher and legacy migration.

## Acceptance criteria

- **Given** an interrupted fallback publication after the package move,
  **then** a durable journal remains and `recover_fallback` completes the
  verified V2 pair from the staged generation (or restores V1 when the new
  generation is unavailable).
- **Given** normal fallback publication, **then** both public paths verify and
  the journal/generation/backups are cleaned up.
- **Given** a new fallback publication starts after a crash, **then** recovery
  runs before staging the next package.

## Test scenarios

- `tests/deployment.rs`:
  `fallback_publication_recovers_after_abrupt_exit`

## Plan and task list

1. Stage and verify package/archive in a fallback generation.
2. Write/update a durable journal around backup, package, archive and verify
   steps.
3. Implement roll-forward/rollback recovery and call it at publisher startup.
4. Add the abrupt-exit fixture and run deployment tests.

## Verification

- Child exits 74 after package move; recovery completes both V2 paths, verifier
  passes and the journal is removed.
