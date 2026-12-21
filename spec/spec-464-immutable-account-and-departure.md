# Spec 464 — Immutable account submissions and departure ownership

## Purpose and scope

Resolve twelfth-review findings R12-06 and R12-07 (previously R8-08 and
R8-09): password-change completion read the mutable settings draft instead of
its submitted value, and closing discarded the account-job receiver while a
remote account mutation could still finish. This spec owns immutable submitted
values in `AccountJobPurpose`, clears sensitive drafts according to a defined
completion policy, disables credential controls while busy, and makes close
wait for the active account operation before exiting. Explicit
disconnect/logout keeps its existing session-replacement policy where a
departed account result is ignored. Disjoint application routing through a
separate account controller remains a follow-up UI organization item.

## Evidence

- `src/ui/apply/server.rs` finished password change by reading
  `std::mem::take(&mut self.server.credentials.new_password)` and preferring
  that later draft over the submitted job value.
- `src/ui/transition/mod.rs::request_close` set `self.server.account_job = None`,
  dropping the only result receiver before the remote operation finished.
- `src/ui/dialogs/settings_pages/server.rs` left credential fields and action
  buttons editable while `server.busy`.

## Acceptance criteria

- Given a delayed successful password change while the editable draft is
  changed, when the result arrives, then reconnection uses the submitted
  password and not the later draft.
- Given duplicate account mutations are attempted while one is active, then
  they are rejected.
- Given an account operation completes (success, error or disconnected worker),
  then sensitive submitted/draft credential values are cleared according to the
  operation purpose.
- Given credential controls are rendered while a server/account operation is
  busy, then the relevant controls are disabled consistently.
- Given the window is closing while an account operation is pending, then the
  close request is canceled/waiting until the operation result is observed,
  and close proceeds after completion.

## Test scenarios (written before implementation)

1. `tests/remote.rs` `remote_password_change_uses_submitted_value_not_later_draft`:
   gated password endpoint, change draft while in flight, assert duplicate
   rejection, capture reconnect login body contains submitted password and not
   later draft, assert drafts cleared.
2. `tests/remote.rs` `closing_waits_for_a_pending_account_operation`:
   gated password change, request close, assert `CancelClose` without `Close`
   across frames while pending, release, assert close completes.
3. Existing `remote_password_change_keeps_frames_interactive_and_rejects_duplicates`,
   `remote_password_reset_result_after_session_replacement_is_ignored` and
   desktop transition tests remain green.

## Design

- `AccountJobPurpose` remains the immutable submission owner (`url`, `email`,
  submitted password/operation data); completion never reads current editable
  drafts for meaning.
- `clear_account_job_drafts` clears submitted secret fields on every terminal
  outcome: password-change current/new/confirm, reset password, registration
  password/invite token.
- Server settings rendering wraps its controls in
  `ui.add_enabled_ui(!server.busy, ...)`, leaving layout intact while disabling
  credential edits and actions during an operation.
- Close no longer clears `account_job`; `departure_readiness` stays `Pending`
  while an account job exists, and shutdown polling drains `poll_account_job`.
  Disconnect/logout session replacement still intentionally clears the old
  job so stale results cannot reach the replacement session.

## Plan / tasks

- [x] Add failing draft/reconnect and close-ownership regressions.
- [x] Make completion use only immutable job values and clear sensitive drafts.
- [x] Disable busy credential controls and wait for account jobs on close.
- [x] Update review ledger, spec index, changelog and UI notes.
- [x] Run remote/UI/cluster tests and quality gates.
