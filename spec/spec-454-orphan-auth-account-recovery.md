# Spec 454 - Recover from auth deletion failure during membership removal

## Purpose and evidence

Resolve R11-05. Membership removal commits the collaboration document before
deleting the auth account; if auth deletion fails, an orphan auth account and
sessions remain with a member id no longer in the roster. Re-inviting the same
email later skips invitation creation because an account exists, registration
returns conflict, and login rejects the orphan member id.

## Acceptance criteria

- After a post-roster auth deletion failure, existing sessions cannot access
  workspace resources and the removal API reports the failure.
- Re-inviting the same email reconciles an orphan auth account whose member id
  is absent from the roster by assigning the new member id and clearing old
  sessions, so the existing credentials can sign in again without manual store
  repair.
- Registration also handles an orphan account consistently by replacing its
  member id instead of returning a conflict; active accounts still conflict.

## Test scenarios

- `tests/auth.rs`: auth store fails `delete_account` once; owner removal
  returns 500, old guest session is rejected, and login before reconciliation
  fails; re-invitation updates the same auth account to the new member id and
  the original password logs in with access to the workspace.

## Plan

- [x] Detect and reconcile orphan auth accounts in invitation flow.
- [x] Handle orphan accounts in registration and purge old sessions.
- [x] Add failure-injection and re-invitation login regression.

## Verification

- Red, `cargo test --locked --no-default-features --test auth orphan_auth_account_is_reconciled_when_the_email_is_reinvited` failed re-login with `account has no workspace member`.
- Green, the same test passes: removal returns 500 on injected auth failure, old guest sessions are denied, and re-invitation reassigns the orphan account to the new member id, clears old sessions and permits login with the original password.
- Registration accepts an orphan account with a valid invitation instead of reporting a conflict while preserving the existing active-account conflict path.
