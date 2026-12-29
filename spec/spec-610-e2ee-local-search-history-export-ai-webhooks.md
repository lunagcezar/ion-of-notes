# Spec 610 — E2EE local search, history, export, AI policy and webhooks

## Scope and evidence

ADR-029 states which features remain client-side in E2EE mode: local search,
encrypted history, client-side export, local AI, metadata-only webhooks and a
reduced-trust browser notice. This spec implements the client helpers and
server-side webhook redaction for E2EE workspaces.

## Acceptance and tests

- Given encrypted page records and a workspace key, then
  `decrypt_workspace_pages` decrypts all records with HKDF page keys and
  `search_e2ee_pages` returns ranked local matches from decrypted titles/bodies
  without sending query/text to the server; wrong key fails.
- Given encrypted records, then `export_e2ee_pages` decrypts them into a
  temporary in-memory workspace and returns the existing Markdown/CSV export
  tree; exported Markdown includes titles/content while encrypted records keep
  no plaintext.
- Given local history saves, then `EncryptedLocalStore` persists two encrypted
  page versions privately, lists versions 1/2, loads/decrypts each version and
  rejects cross-workspace access; files contain no plaintext.
- Given AI policy, then local AI is allowed in both modes, server AI is allowed
  for conventional workspaces or only with explicit plaintext disclosure in
  E2EE mode.
- Given E2EE webhooks, then server-emitted webhook data in E2EE mode is empty
  JSON (`{}`), never page title/content; encrypted page updates still notify
  metadata-only events; plaintext routes remain disabled.
- Given docs/requirements/changelog/spec catalog, then the client-side boundary
  and browser reduced-trust notice are documented.

## Test scenarios

`tests/e2ee_local_features.rs`: decrypt/local search/wrong key, export tree,
local history versions/plaintext scan/cross-workspace rejection, AI policy and
webhook data redaction on E2EE page update.

## Plan

Add decryption/search/AI-policy helpers in `ion-model::e2ee`, local history and
export helpers in `src/e2ee.rs`, redact webhook data in E2EE mode and emit a
metadata-only page event on encrypted page updates, then update docs/tests.
