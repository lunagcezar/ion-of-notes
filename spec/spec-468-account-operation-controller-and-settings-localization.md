# Spec 468 — Account operation controller and pending-state localization

## Purpose and scope

Complete the remaining desktop account-operation ownership follow-up (R8-11)
and the server-settings pending-state localization/accessibility review from
the twelfth review. Account job state, immutable submitted values, duplicate
prevention, session identity, completion draft policy and departure visibility
move into one `ui/account_operations` controller with a narrow rendering
projection. Server settings copy is localized and pending account operations
expose a visible and accessible status while credential controls are disabled.
Explicit disconnect/logout keeps its intentional session-replacement result
discard policy.

## Evidence

- Previous state lived across `ui/account_job.rs`, `ui/app.rs` `ServerState`,
  `ui/apply/server.rs`, `ui/transition/` and `ui/view.rs`.
- `src/ui/dialogs/settings_pages/server.rs` contained raw English description,
  pending/tip copy and placeholder-only password labels.
- R12 section 7.1 asked for consistent pending-control semantics and a
  dedicated server-settings localization/operation-state review.

## Acceptance criteria

- Given an account mutation, then one controller owns active job state,
  immutable submitted values, session identity, duplicate rejection, completion
  draft clearing and departure visibility; rendering receives only
  `AccountOperationView`.
- Given an existing session replacement (disconnect/logout), then the old
  account result remains ignored by the replacement session.
- Given a pending account operation, then server settings show a localized
  action-specific pending label, disable credential controls/actions, and
  expose the pending status in the accessibility tree.
- Given every supported locale, then server settings copy and pending labels
  are catalogued and translated, and credential fields have explicit labels.
- Given the delayed account operation tests, then password change, password
  reset, registration and closed-window wait behavior remain green.

## Test scenarios (written before implementation)

1. `tests/architecture.rs` `account_operation_lifecycle_is_owned_by_one_controller`:
   controller methods/view/types exist, old split `account_job` module is gone,
   view exposes `AccountOperationView`, readiness checks controller pending state.
2. `tests/i18n.rs` `server_settings_copy_is_localized_and_catalogued`: every
   server-settings source key and pending label exists in en/pt-BR/eo and
   differs from English; no raw UI copy remains except technical hints.
3. `tests/visual_matrix.rs` `server_settings_render_localized_labels_and_accessible_fields`:
   render server settings in all locales and verify translated headings,
   labels and actions.
4. `tests/remote.rs` `remote_password_change_uses_submitted_value_not_later_draft`:
   pending operation label is visible and accessible, duplicate attempts are
   rejected, disabled action is exposed, reconnection uses the submitted value
   and drafts clear after completion.
5. Existing `tests/remote.rs` delayed password/reset/registration and
   `closing_waits_for_a_pending_account_operation` regressions remain green.

## Design

- New `src/ui/account_operations.rs` owns `AccountJob`, `AccountJobPurpose`,
  `AccountOperations`, `AccountOperationAction`, `AccountOperationView`,
  `AccountPoll`, duplicate rejection, session-scoped polling and sensitive
  draft clearing per purpose.
- `ServerState` stores `AccountOperations`; `ServerView` carries
  `AccountOperationView`; readiness and close consult controller
  `is_pending()`; old `account_job.rs` is removed.
- Server settings wraps all copy in `ui_text`, uses labeled credential fields,
  renders a localized pending label with `WidgetInfo` label semantics, and
  disables controls while busy.

## Plan / tasks

- [x] Add failing controller-ownership, localization and pending-state tests.
- [x] Extract `account_operations` controller and narrow view projection.
- [x] Localize server settings and expose pending accessible status.
- [x] Update docs, module tree, review ledger, spec index and changelog.
- [x] Run architecture/i18n/visual-matrix/remote/UI tests and quality gates.
