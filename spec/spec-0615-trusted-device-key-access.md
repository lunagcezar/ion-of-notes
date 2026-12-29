# Spec 615 — Trusted-device key access across restarts and shutdowns

## Scope and evidence

Spec 614 wired the desktop UI to create/lock/unlock E2EE workspaces, but the
only unlock path after an explicit lock or restart without a cached key was the
one-time recovery key. The user asked for the trusted-device model used by
WhatsApp, Signal, Tailscale and Element/Matrix: a trusted device keeps access
across restarts and shutdowns, while the recovery key is a fallback for a new
or revoked device. The UX comparison and primary-source citations are in
`docs/security/e2ee-device-ux.md`.

## Acceptance criteria

- Given a newly initialized E2EE workspace, then the desktop device enrollment
  includes an HPKE `key_envelope` sealing the workspace content key to that
  device's X25519 key, bound by AAD to workspace/member/device, and the server
  validates and stores only the opaque envelope if the structure is valid.
- Given the local device identity in `CredentialStore` and its sealed envelope
  in the server device record, when the local cached key is cleared (explicit
  lock, restart or shutdown), then the device unlocks the workspace through
  `unlock_e2ee_workspace_with_device` without asking for the recovery key and
  restores the local key.
- Given the trusted-device envelope is tampered with, the device is revoked or
  the device identity is absent, then device unlock fails closed and the
  recovery key still unlocks the workspace as the fallback.
- Given the desktop Settings → Workspace → Encryption page is locked on a
  device with a local identity, then the primary action is "Unlock on this
  device" and "Use recovery key instead" reveals the secondary recovery form;
  without a local device identity the recovery form is shown directly.
- Given the app is restarted with the same credential store and server state,
  then a previously trusted device remains usable without recovery-key input.
- Given documentation and tests, then the data model, API contract, E2EE
  security contract, requirements, changelog and spec index describe the new
  behavior and verification.

## Test scenarios

- `tests/e2ee_identity.rs`:
  `device_content_key_envelope_is_bound_to_the_device`,
  `server_validates_and_stores_a_device_key_envelope`,
  `trusted_device_envelope_unlocks_across_lock_and_restart`.
- `tests/ui.rs`:
  `e2ee_settings_page_enables_locks_and_unlocks_empty_workspace`,
  `trusted_device_unlocks_after_lock_and_restart_without_recovery_key`.

## Plan and tasks

1. Extend the device model with optional `key_envelope`, HPKE validation,
   content-key seal/open helpers and enrollment helper.
2. Validate/store the envelope in the v2 device enrollment route; include the
   envelope during desktop workspace initialization.
3. Add trusted-device unlock helper and recovery fallback; keep local device
   identity across explicit locks.
4. Make trusted-device unlock the primary locked UI action, keep recovery as a
   secondary explicit fallback, update locales and add restart UI coverage.
5. Document the UX references, update security/data-model/API/requirements docs
   and run the local gates.

## Verification

- Red observed before implementation: `cargo test --locked --no-default-features
  --test e2ee_identity trusted_device_envelope_unlocks_across_lock_and_restart`
  failed to compile because `key_envelope`, `seal_content_key`,
  `open_content_key` and `unlock_e2ee_workspace_with_device` did not exist.
- Green: `cargo test --locked --no-default-features --test e2ee_identity`
  passed 8 tests; targeted UI tests passed; full gates are recorded in the
  final report for this batch.
