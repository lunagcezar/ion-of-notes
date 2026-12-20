# Spec 417 — Honest credential fallback and temporary sweep

## Purpose and evidence

Resolve R7-09. Unix keyring failures are classified as unavailable and
silently written to a plaintext fallback file while migration reports
`Completed`; crash-left `.ion-credential-*.tmp` files can contain tokens.

## Acceptance criteria

- Native store unavailability vs explicit fallback is distinguishable in credential diagnostics/migration outcome, and fallback location is reported once without leaking secrets.
- Migration reports `Completed` only when the requested native backend stored the token; fallback produces `Fallback`/unavailable with honest metadata state.
- Temporary credential files are created/cleaned atomically and crash-left temporary files are swept safely at startup or avoided (`create_new` private temp + sweep).
- Tests cover provider unavailable, explicit disable, fallback used during migration, metadata write failure, and temp-file cleanup on Unix/Windows.

## Test scenarios (written before implementation)

- `tests/credentials.rs` — fallback migration outcome, disabled store, temp cleanup.

## Design

Extend `CredentialMigration`/store result with backend/fallback status, distinguish keyring permission/access failures from platform-unavailable where possible, sweep temporary files in the credential metadata directory during startup, and document plaintext fallback boundary.

## Plan

- [ ] Report credential backend/fallback explicitly.
- [ ] Sweep/avoid crash-left credential temp files.
- [ ] Add migration diagnostics tests and docs.
