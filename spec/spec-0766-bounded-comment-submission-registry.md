# Spec 0766: Bounded session-scoped desktop comment submission registry

## Purpose and scope

Close R29-08. The desktop `CommentSubmission` store is now a dedicated
registry with digest identities scoped by workspace/member/transport, entry and
byte budgets, retention expiry, in-flight protection, deterministic removal,
permanent-error discard, explicit cancellation, session-scope clearing and
content-free counters.

## Evidence used

- R29-08 static inspection: unbounded map keyed by raw intent string, no
  capacity/expiry/session cleanup/account scope/counters.
- `src/ui/app.rs`, `src/ui/apply/comments.rs`.

## Acceptance criteria

- **Given** the registry reaches entry or byte capacity, **then** settled
  entries evict oldest-first; in-flight entries remain protected and new
  intents fail closed with a rejection counter.
- **Given** an attempt succeeds, permanently fails or is explicitly cancelled,
  **then** its entry is removed deterministically.
- **Given** retention expires for a settled entry, **then** it is pruned on
  access/statistics.
- **Given** workspace, account or transport scope changes, **then** retained
  submissions are cleared.
- **Given** statistics are requested, **then** only counts/bytes/bounds are
  exposed, never comment content.

## Test scenarios

- `tests/ui.rs`:
  `comment_submission_registry_is_bounded_protected_and_session_scoped`
- Existing composite comment/upload regression suites.

## Plan and task list

1. Add `ui/comment_submissions.rs` registry with limits, scope, expiry,
   protection and classification helper.
2. Replace the app map and wire local/remote/result/cancel/session paths.
3. Add registry regression and update module tree/docs.

## Verification

- Green: registry regression passes with eviction, in-flight rejection,
  expiry and scope clearing verified; architecture docs list the new module.
