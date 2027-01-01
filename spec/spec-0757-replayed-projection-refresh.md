# Spec 0757: Refresh current resource projections after replayed mutations

## Purpose and scope

Close R28-04. When a keyed mutation is retried after the original response was
lost, the server replays its stored historical response body. That receipt is
correct for deduplication but can contain an older resource projection than
the current state if another update happened in between. The v2 client now
detects replayed receipts and refetches the current comment resource for
comment create/update/state operations instead of returning and projecting the
historical DTO.

## Evidence used

- R28-04: composite comment state retry returned an old `read=true` DTO while
  server state had advanced to `read=false` after an intervening update; the
  client replaced its local projection with the historical response.
- `crates/ion-client/src/lib.rs`, `src/client/comments.rs`,
  `src/server/routes/v2.rs::replay_idempotent_response`.

## Acceptance criteria

- **Given** a keyed mutation response that is a replayed stored receipt, **then**
  the client recognises the receipt marker and separates the historical
  response from the current resource projection.
- **Given** a lost composite comment-state response followed by a newer
  `read=false` update and retry of the original composite request, **then** the
  retry returns the current projection (`read=false`, reaction retained)
  instead of the historical `read=true` DTO.
- **Given** a fresh (non-replayed) mutation response, **then** the client keeps
  the single response path without an extra read.
- **Given** a replayed comment body or comment creation response, **then** the
  client refreshes the comment when available instead of returning stale
  content.

## Test scenarios

- `tests/remote.rs`:
  `replayed_comment_state_returns_current_projection_after_newer_update`
- Existing `multi_field_comment_state_retry_preserves_composite_intent` and
  comment/upload replay regressions.

## Plan and task list

1. Add the red replay-projection regression with the lost composite response,
   newer read update and retry.
2. Add a replay-aware v2 call helper that marks stored-receipt responses while
   preserving pending-identity completion and decode-before-acknowledge rules.
3. Refetch comment state/body/creation on replay; run remote/comment tests and
   update docs/changelog/index.

## Verification

- Green: the regression failed with `read=true` before the change and now
  returns the current `read=false` projection with reaction retained; existing
  composite intent tests pass.
