# Spec 0743: Separate new client intents from pending retries

## Purpose and scope

Close R25-04: pending mutation identities were looked up only by request
fingerprint. After a resource mutation lost its response, a later successful
mutation on the same resource changed the resource state, but a subsequent
identical request still matched the old fingerprint and replayed the stale
response without executing. Pending entries now carry their resource path;
a successful resource-scoped mutation supersedes older uncertain intents on
that path so later identical content is treated as a new user intent.

## Evidence used

- R25-04 reproduction: comment resolve response lost, reopen succeeded, then
  resolve again reused the old identity; client received `resolved=true` while
  the server remained open.
- Specs 0733, 0735, 0736 and 0739 client intent lifecycle and bounded storage.

## Acceptance criteria

- **Given** an uncertain mutation on a resource path, **when** another
  mutation on the same resource path succeeds, **then** the older pending
  identity is superseded and removed.
- **Given** the user repeats the earlier content after that intervening
  successful change, **then** a fresh idempotency key is sent and the server
  executes the new intent.
- **Given** collection-create POST requests with different payloads, **then**
  a successful create does not invalidate pending creates for other resources.
- **Given** a retry with no intervening successful resource mutation, **then**
  the original pending identity is still reused.
- **Given** pending-store stats, **then** superseded intents are counted.

## Test scenarios

- `tests/remote.rs`:
  `new_comment_state_intent_after_a_completed_change_uses_a_fresh_identity`
- Existing client pending identity/reconciliation tests.

## Plan and task list

1. Add the red resolve -> reopen -> resolve lifecycle regression.
2. Store normalized resource path with pending entries and supersede other
   entries for the same path when a resource-scoped mutation completes.
3. Keep collection POST creates independent and expose superseded count in
   pending stats.
4. Run remote/client tests; update docs/changelog/index.

## Verification

- Red: the second resolve replayed the old response and the server stayed
  unresolved.
- Green: the second resolve executes, returning `resolved=true` and reading
  `resolved=true` from the server.
