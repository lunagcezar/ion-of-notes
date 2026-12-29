# Spec 0653 — Consolidate encrypted page snapshot writes

## Purpose and evidence

R19 found separate encryption paths and duplicate write logic for private
workspace-key pages and MLS-managed shared pages. Both already share the
`CollabState.e2ee_pages` namespace and revision contract, but the server had
two copies of snapshot validation, optimistic revision checks, timestamps and
metadata updates.

## Scope

Route every encrypted page snapshot write (legacy workspace-key PUT and MLS
`Advance`/`Save`) through one server helper that validates ciphertext
structure, enforces expected revision, increments the revision and records
`updated_at`/`updated_by`. Keep the explicit guard that prevents the legacy
PUT route from bypassing MLS epoch validation.

## Acceptance criteria

- Given a private or MLS page write, then both go through the same page record
  writer with identical revisioning and metadata.
- Given a stale expected revision, then the write returns 409 conflict without
  modifying stored ciphertext.
- Given an MLS-managed page, then the legacy page PUT route remains rejected
  with 409 instead of bypassing MLS epochs.
- Existing private page and MLS sharing behavior remains unchanged.

## Test scenarios

Existing `tests/e2ee_sharing.rs` (including managed MLS grants, stale writes,
legacy bypass rejection and save replay) and `tests/e2ee_local_features.rs`
exercise both sides of the shared writer.

## Verification

`cargo test --locked --test e2ee_sharing --test e2ee_local_features` passed;
desktop/core checks pass. Refactor preserves existing behavior and metadata.
