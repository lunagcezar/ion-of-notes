# Spec 254 — Distinguish directory loading, failure and empty results

## Purpose and evidence

Review finding R-06 identifies a directory failure that looks like an empty
member list. Directory-backed surfaces share one cached roster.

## Acceptance criteria

- Given a remote request in flight, then the directory shows loading while
  retaining any previously loaded members.
- Given a failed refresh, then the surface exposes a retry action and keeps
  cached members. The empty-directory message is reserved for successful
  empty results.
- Given a successful retry, then all directory-backed surfaces read the
  same updated state without another navigation action.

## Test scenarios

Drive desktop search through the loopback transport. The member endpoint
fails once and then returns an empty result. Activate Retry through
AccessKit and verify the successful empty state replaces the failure.

## Plan

- [x] Observe the missing Retry action.
- [x] Share directory status and retry across consumers.
- [x] Run the full suite.
