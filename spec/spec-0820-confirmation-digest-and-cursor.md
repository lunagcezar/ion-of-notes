# Spec 0820: Validate reconstructed confirmation digest and advance cursor safely

## Purpose and scope

Close R32-01 safety follow-up. `WorkspaceConfirmation::apply_to` must recompute
the candidate workspace revision digest and reject any deltas whose
reconstruction does not match the server-declared digest. The remote desktop
must advance its confirmation cursor only after the verified candidate has been
installed; mismatches retain the old cursor and request a full snapshot.

## Evidence used

- R32 recommendation to recalculate digest and request a full snapshot on
  divergence.
- Spec 0819 exact entity scope and spec 0809 confirmation cursor.

## Acceptance criteria

- **Given** a valid incremental confirmation, **then** reconstruction equals
  the full workspace and its recomputed digest matches the declared digest.
- **Given** a tampered digest or page payload, **then** `apply_to` returns
  `None` and the client falls back to a full snapshot.
- **Given** remote confirmation installation, **then** the confirmation cursor
  advances only after verified reconstruction succeeds.

## Test scenarios

- `tests/client.rs::incremental_confirmation_rejects_tampered_digest_and_content`
- Existing incremental confirmation client tests.

## Plan and task list

1. Recompute digest inside `WorkspaceConfirmation::apply_to` and reject
   mismatches.
2. Move remote cursor advancement after verified installation.
3. Verify red/green behavior and commit.

## Verification

- Red test panicked because a tampered digest was accepted.
- Green targeted client test accepts valid reconstruction and rejects both
  altered digest and altered page content.
