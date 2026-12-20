# Spec 441 - Honest local-desktop database backend resolution

## Purpose and evidence

Resolve R9-05. In local-desktop mode the resolver defaults the declared backend
to SQLite but silently selects `JsonFiles` when `--database` is absent; an
explicit `ION_OF_NOTES_DATABASE_BACKEND=sqlite` is also ignored.

## Acceptance criteria

- Local-desktop resolution rejects conflicting explicit backend declarations
  and missing `--database` when SQLite is explicitly requested, with an
  actionable error.
- Legacy no-mode startup keeps its historical JSON/SQLite behavior; explicit
  JSON or SQLite configuration selects the matching adapter only.
- Tests cover default local mode, explicit SQLite with/without `--database`,
  explicit JSON with `--database` conflict and valid paths.

## Test scenarios

- `tests/cluster.rs`: resolver matrix for local-desktop explicit/default
  backends and conflicting `--database`.

## Plan

- [ ] Make local-desktop declared backend selection explicit and fail closed.
- [ ] Add resolver regression tests and update docs.
