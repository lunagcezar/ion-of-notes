# Spec 526 - Candidate collaboration persistence and rejected-mutation isolation

## Purpose and scope

Address R16-02 from the sixteenth deep code review. Membership, sharing,
invitation and webhook mutation paths modified the live `CollabState` before
persistence. When persistence failed, the failed mutation stayed in memory and
a later unrelated write could make it durable.

## Acceptance criteria

- Member invitations, invite-token issuance, page shares, webhook subscription
  create/verify/delete, dead-letter requeue, registration invite consumption
  and webhook outbox transitions operate on a cloned candidate.
- `commit_collab_candidate` installs the candidate only after durable success;
  a failed write leaves both the in-memory and durable state unchanged.
- A later successful unrelated workspace write never persists a previously
  rejected membership or share mutation, including after restart.
- Regression
  `tests/cluster.rs::rejected_collaboration_mutations_do_not_become_durable_later`
  covers failed membership and share writes followed by an unrelated write and
  fresh-node reload.

## Design

`src/server/usecases/sharing.rs`, `src/server/services/webhooks.rs` and
`src/server/services/auth.rs` now build a candidate, mutate only it and call
`commit_collab_candidate`. Webhook flush/prepare/apply paths commit their
candidate outbox through `commit_outbox_candidate` and keep the previous
outbox on failure.

## Verification

`cargo test --locked --no-default-features --test cluster rejected_collaboration_mutations_do_not_become_durable_later`
and the cluster regression suite.

## Residual limitations

A committed write whose acknowledgment is lost still reports an error to the
caller; spec 527 adds mandatory projection invalidation and recovery for that
uncertain outcome.
