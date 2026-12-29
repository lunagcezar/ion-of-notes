# Spec 525 - Advance the authoritative collaboration generation

## Purpose and scope

Address R16-01 (authoritative revision advancement) and the associated
collaboration revision gap from the sixteenth deep code review. Several
persistent collaboration mutations changed sharing, invitations, webhooks,
notifications or schedules without advancing `CollabState::version`. Two
writes could therefore carry the same expected collaboration revision, and the
read snapshot cache could reuse stale collaboration state.

## Acceptance criteria

- Every `commit_collab_candidate` advances `CollabState::version` at least once
  beyond the current in-memory version; callers that already bumped it keep a
  single increment.
- `persist_collab` advances the authoritative collaboration version for its
  direct callers.
- PostgreSQL fencing rejects a collaboration write whose metadata changed
  while its version did not advance; an identical retry/workspace-only write
  with unchanged collaboration metadata remains accepted.
- Errors from rejected writes leave no publication or mutation outcome.
- Regression
  `tests/cluster.rs::collaboration_mutations_advance_generation_and_reject_stale_overwrites`
  proves invitation and idempotent share writes advance the version, trigger a
  reload on a stale node, and preserve the acknowledged member.
- Regression
  `tests/multi_node_postgres.rs::postgres_same_logical_collaboration_revision_cannot_overwrite_authoritative_state`
  proves same-version collaboration changes fail closed while advanced
  revisions and unchanged collaboration metadata succeed.

## Design

`WorkspaceServer::advance_collab_generation` enforces monotonic increments in
`src/server/persistence.rs`. `PostgresStore` compares the incoming metadata
with the stored row in `write_collab` when the incoming version does not
advance, rejecting divergent content with `PermissionDenied` before any
publication/outcome row is written.

## Verification

`cargo test --locked --test cluster collaboration_mutations_advance_generation_and_reject_stale_overwrites`
and the PostgreSQL multi-node suite with required external tests.

## Residual limitations

The logical collaboration counter remains the fencing revision; no schema
migration was required.
