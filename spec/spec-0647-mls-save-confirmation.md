# Spec 0647 — Reconcile repeated MLS saves and lost confirmations

## Purpose and evidence

R19-04 reproduced that replaying the exact same signed `MlsAction::Save`
request returned HTTP 409 after the first save succeeded. A lost HTTP response
therefore looked like a legitimate conflict. Access transactions
(`MlsAction::Advance`) already recorded signed request identities, but saves
had no persistent receipt.

## Scope

Persist bounded save receipts on each MLS group (request id, signature,
expected revision, epoch and confirmed revision). Replayed signed saves return
the applied confirmation without writing again. The desktop sharing session
also stores the signed save request and candidate checkpoint before sending,
so a retry reconciles through the same request identity.

## Acceptance criteria

- Given an accepted MLS save request, when the exact same signed request is
  submitted again, then the server returns HTTP 200 with the confirmed page
  revision and does not change stored ciphertext or revision again.
- Given a request id already recorded for a save, when a different signature
  is presented with that id, then the server rejects it as a conflict.
- Given a legitimate newer revision write from another client, when that
  different request is submitted with a stale expected revision, then the
  server still returns 409.
- Given a lost save response, when the desktop retries, then the saved request
  and checkpoint are reused, the acknowledgment is reconciled from the server
  receipt and the stored page matches the edited snapshot.
- Save receipts are retained in a bounded per-group list.

## Test scenarios

1. Replay the same signed save twice in
   `managed_mls_page_grants_rotates_and_rejects_a_stale_writer`, checking HTTP
   200, revision and SQLite persisted state.
2. New test `mls_save_reconciles_lost_confirmation_with_the_same_request`
   drops the first save response, retries through `SharingSession::save` and
   verifies receipt, reopened checkpoint and stored page content.
3. Existing stale save and consumed package conflicts remain green.

## Plan

1. Add `MlsSaveReceipt` and `save_receipts` (serde default) to
   `MlsGroupState`.
2. Record a receipt atomically with each accepted save and prune to 64.
3. Return the existing confirmation when the same request identity replays.
4. Persist pending desktop saves and reconcile lost acknowledgements.
5. Update data-model and API/requirements notes.

## Verification

Red: replaying the accepted save returned HTTP 409
`encrypted page revision changed`. Green: replay returns HTTP 200 with
revision 4; the client lost-ack test recovers revision 3 and decrypts the edited
title after reopening the device checkpoint. All 11 sharing tests pass.
