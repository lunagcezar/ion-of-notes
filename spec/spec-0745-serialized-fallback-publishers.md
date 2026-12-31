# Spec 0745: Serialize concurrent fallback publishers and recovery

## Purpose and scope

Close R25-05: the POSIX generation publisher used an inter-process lock, but
the fallback publisher recovered journals and moved public artifacts without
equivalent mutual exclusion. A second publisher could recover and clean up a
journal owned by an active publisher, after which the first publisher resumed
and left both public paths missing. POSIX and fallback publication/recovery
now share one inter-process publication lock for the complete recover,
stage, move, verify and cleanup sequence; journals also record owner token and
pid.

## Evidence used

- R25-05 reproduction: publisher A prepared V2 journal, publisher B recovered
  and completed V3, A resumed and was killed after public moves, leaving no
  public directory/archive/journal.
- Specs 0704, 0722, 0729 and 0737 generation and fallback publication.

## Acceptance criteria

- **Given** publisher A holds an in-progress fallback journal, **then**
  publisher B blocks on the shared publication lock before recovery or staging.
- **Given** publisher A is killed abruptly while holding the lock, **then** the
  OS releases the lock, B recovers the abandoned journal and publishes a
  complete verified V3 pair.
- **Given** repeated recovery after B completes, **then** the verified pair
  remains intact.
- **Given** the fallback journal, **then** it records the owning token and pid.
- **Given** POSIX generation publication, **then** it uses the same lock path
  and remains atomic.

## Test scenarios

- `tests/deployment.rs`:
  `fallback_publication_recovers_after_abrupt_exit` extended with a blocked
  second publisher, abrupt kill of the first publisher, V7 verification and
  repeated recovery.

## Plan and task list

1. Extend the deployment regression with concurrent publisher processes and
   observe B completing while A is paused.
2. Add a shared cross-process publication lock context manager (flock on
   POSIX, msvcrt on Windows), use it for POSIX, fallback and public recovery,
   and keep recovery internal under an already-held lock.
3. Add journal owner/pid metadata.
4. Run deployment tests; update docs/changelog/index.

## Verification

- Red: publisher B completed while A still held the active fallback journal.
- Green: deployment fallback regression passes; B waits, recovers after A is
  killed, publishes V7 and repeated recovery preserves V7.
