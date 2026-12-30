# Spec 0704: Recoverable package generation publication

## Purpose and scope

Close R21-06: publication replaced the package directory and archive with two
independent moves, so an interruption between them left a new directory and an
old archive (or vice versa). Publish verified package/archive pairs into
immutable generation directories and switch both stable paths through one
atomic `current` pointer as the final step. Use backup/rollback publication on
platforms without reliable symlinks, and update all Bash/PowerShell packagers.

## Evidence used

- R21-06 reproduction on Linux: failing the last move left directory V2 and
  archive V1; the manifest verifier reported divergent contents.
- Spec 0685 transactional staging and spec 0696 verified package identity.

## Acceptance criteria

- **Given** a first verified package/archive pair, **when** publication
  succeeds, **then** the output directory and archive are stable paths through
  one generation pointer and verify together.
- **Given** an existing verified distribution, **when** a later package fails
  staging or archive verification, **then** the previous directory and archive
  remain the active pair.
- **Given** a later verified package/archive pair, **when** publication
  succeeds, **then** both stable paths switch to the same new generation and
  verify together.
- **Given** all six packaging scripts (Linux/Android/Windows, Bash and
  PowerShell), **then** publication goes through the shared recoverable helper
  instead of independent `rm`/`mv` steps.

## Test scenarios

- `tests/deployment.rs`:
  - `package_publication_uses_one_generation_pointer_and_preserves_previous_on_failure`
  - `packaging_scripts_stage_transactionally_and_verify_manifests`

## Plan and task list

1. Add the shared `scripts/package_publish.py` generation/symlink publisher with
   backup/rollback fallback.
2. Resolve symlinked package paths in `package_manifest.py verify`.
3. Route all six packaging scripts through the publisher.
4. Add deployment tests and update packaging docs, changelog and index.

## Verification

- `cargo test --test deployment package` passed: V1 publication, corrupt V2
  failure preserving V1, V2 atomic switch and verifier success.
- Script drift test requires `package_publish.py` in every Bash/PowerShell
  packager.
