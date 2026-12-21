# Spec 463 — Recoverable membership and account reassignment

## Purpose and scope

Resolve the twelfth-review finding R12-05. Membership removal, reinvitation
orphan-account reassignment and old-session cleanup previously spanned
separate roster and auth-store writes; a failure after roster commit or a
failure during session cleanup could leave membership and authentication
records disagreeing with only a warning. This spec persists explicit
`MembershipRecovery` records in the collaboration state with the roster
commit, reconciles auth-store operations idempotently, retries deferred
recovery on later requests, and supports restart recovery. Transactional
auth+roster adapters remain a future optimization; the durable recovery log is
the cross-store contract for existing adapters.

## Evidence

- `src/server/people.rs` committed the roster before `replace_orphan_account`;
  account upsert could fail after roster commit and session cleanup failure was
  only logged.
- `src/server/services/auth.rs` registration performed orphan reassignment and
  session cleanup across separate stores.
- The twelfth review listed failure combinations where membership and
  authentication records disagree.

## Acceptance criteria

- Given account deletion fails after membership removal, when the server
  restarts, then a durable `PendingAccountRemoval` record is retried and
  removes the account and sessions, leaving roster and auth identities
  consistent.
- Given orphan account reassignment fails after reinvitation, then the roster
  commit carries a durable `PendingAccountReassignment` record; repeated failed
  reconciliations preserve it, and a later retry or restart reassigns the
  account to the current member.
- Given session cleanup fails after account reassignment, then a durable
  `PendingSessionCleanup` record remains, repeated invitations keep the same
  member/account identity without duplicates, and later recovery removes old
  sessions.
- Given reconciliation fails twice before succeeding, then the pending record
  stays recoverable and completes on the later attempt.
- Given recovered membership and authentication records exist, then the
  account's member id equals the roster member id and old sessions are rejected.

## Test scenarios (written before implementation)

1. `tests/auth.rs` `membership_removal_failure_recovers_after_restart`:
   fail deletion once, observe 500 + persisted pending removal, reload server
   from JSON collaboration store, reconcile, verify account gone, sessions
   cleared and old session rejected.
2. `tests/auth.rs` `membership_reassignment_failure_persists_and_reconciles_after_restart`:
   removal failure → reinvitation with three upsert failures fails twice and
   persists `PendingAccountReassignment`; restart recovery reassigns account,
   roster has one member for the email and old password logs into the new
   member id.
3. `tests/auth.rs` `membership_session_cleanup_failure_recovers_and_repeated_reinvitation_is_consistent`:
   reassignment then session cleanup failure persists `PendingSessionCleanup`;
   repeated invitation is idempotent; restart cleanup clears old sessions and
   preserves the new member identity.
4. Existing `orphan_auth_account_is_reconciled_when_the_email_is_reinvited`,
   `invited_member_can_register_change_and_reset_password` and cluster roster
   tests remain green.

## Design

- `MembershipRecovery` has `PendingAccountRemoval`, `PendingAccountReassignment`,
  `PendingSessionCleanup` and a terminal `Completed` variant. The persisted
  list lives in `CollabState.membership_recoveries` and is committed atomically
  with roster changes (JSON/SQLite/collab document persistence).
- `WorkspaceServer::reconcile_membership_recoveries` processes records
  idempotently: delete account → delete old sessions; reassign orphan account
  by email → transition to session cleanup; cleanup sessions → remove record.
  Auth-store failures leave the record durable for retry.
- Invitation/reinvitation and removal add the pending record before the roster
  commit; registration reassigns first and persists pending session cleanup
  with invite consumption. Deferred reassignment/session cleanup runs on
  ordinary requests; pending removals are retried by explicit reconciliation
  or after a reinvitation supersedes them, preserving the spec-454 behavior
  where re-inviting restores the old account.
- Deferred recovery never hides a current request failure; it logs and retains
  the record for the next retry.

## Plan / tasks

- [x] Add failing restart/reassignment/session-cleanup regressions and observe red.
- [x] Add durable `MembershipRecovery` state and idempotent reconciliation.
- [x] Wire removal, invitation, registration and deferred request retry.
- [x] Update review ledger, spec index, changelog and authorization notes.
- [x] Run auth/cluster tests and quality gates.
