# Spec 0853: Atomic evidence publication preserving run history

## Purpose and scope

Close R33-07 publication recommendation. Evidence binding stages a complete
run directory and renames it atomically under
`evidence/<commit>/<artifact>/<run-id>/`, preserving all previous runs instead
of deleting/replacing the artifact directory.

## Evidence used

- Evidence bind previously removed an existing destination directory with
  `shutil.rmtree` before writing new files.
- Package publication uses staged generation pointers; evidence now follows the
  same atomic staging principle.

## Acceptance criteria

- **Given** an existing evidence run, **then** binding another run preserves it
  and creates a new run id directory.
- **Given** failure while staging, **then** incomplete staging directory is
  removed and no published run is modified.
- **Given** run id collision or unsafe characters, **then** bind fails without
  overwriting.

## Test scenarios

- `tests/release.rs::evidence_bundle_binds_validated_components_to_package_bytes`
  extended to bind a second run and assert both runs remain valid.

## Plan and task list

1. Add run-id directory and sibling staging + atomic rename.
2. Preserve previous runs and reject duplicate/unsafe ids.
3. Extend evidence regression and docs, commit.

## Verification

- Release regression passed: first bind published one run, second explicit
  `run-second` bind kept prior run intact and added second complete run.
