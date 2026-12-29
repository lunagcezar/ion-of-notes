# Spec 604 — E2EE threat model and OpenMLS/HPKE protocol decision

## Scope and evidence

After the backup milestone, optional E2EE workspaces are designed before code:
the review approved MLS/OpenMLS + HPKE, page-permission-aware keys, separate
recovery/device approval, rollback protection and a reduced-trust warning for
the web client.

## Acceptance and tests

- Given `docs/security/e2ee.md`, then it defines conventional vs E2EE modes, protected
  assets/adversaries, metadata/device-compromise/lost-key limits, page-level
  group permissions, recovery key, rollback/equivocation detection and browser
  reduced-trust semantics.
- Given ADR-029, then it selects OpenMLS (RFC 9420) + HPKE (RFC 9180) with
  AES-256-GCM/Ed25519/Argon2id roles, rejects custom group protocols and makes
  spec 611 the release security gate.
- Given the browser UI, then it persistently displays the reduced-trust notice
  that E2EE requires the desktop app because the server serves the page.
- Given docs/tests, then `tests/docs.rs` guards the required threat-model terms,
  ADR decision, index links and web notice.

## Plan

Write the threat model and ADR, add the web notice/style, update docs index,
requirements and spec/catalog entries, and add the documentation drift test.
